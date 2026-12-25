#!/usr/bin/env python3
"""Exercise request isolation, real edge logs and dashboard queries without production data."""

import json
from pathlib import Path
import re
import subprocess
import tempfile
import time
import urllib.parse
import urllib.request
import uuid

root = Path(__file__).resolve().parent


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True).strip()


def wait_for(check, description, timeout=60):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            result = check()
            if result:
                return result
        except (OSError, ValueError, AssertionError) as error:
            last = error
        time.sleep(0.2)
    raise AssertionError(f"Timed out waiting for {description}: {last}")


def get(url):
    with urllib.request.urlopen(url, timeout=10) as response:
        return response.read()


# Evaluate shipped PromQL rather than copies of its intended behavior.
api = json.loads((root / 'grafana/dashboards/clumsies-api.json').read_text())
web = json.loads((root / 'grafana/dashboards/clumsies-web.json').read_text())
overview = json.loads((root / 'grafana/dashboards/clumsies-overview.json').read_text())
infrastructure = json.loads((root / 'grafana/dashboards/clumsies-infrastructure.json').read_text())


def panel(dashboard, id):
    return next(p for top in dashboard['panels'] for p in [top] + top.get('panels', []) if p['id'] == id)


def expand(expr, route='.*', method='.*', site='docs.clumsies.ai', request_id=''):
    return expr.replace('$route', route).replace('$method', method).replace('$site', site).replace('${route:regex}', route).replace('${method:regex}', method).replace('${request_id:doublequote}', json.dumps(request_id))


series = [{'series': 'up{job="server"}', 'values': '1x10'}, {'series': 'up{job="caddy"}', 'values': '1x10'}]
for host, slow in [('app.clumsies.ai', False), ('docs.clumsies.ai', True)]:
    for handler in ['subroute', 'file_server']:
        for bound in ['0.1', '1.0', '2.5', '5.0', '+Inf']:
            n = 0 if slow and bound in ['0.1', '1.0', '2.5'] else 10
            series.append({'series': f'caddy_http_request_duration_seconds_bucket{{job="caddy",handler="{handler}",host="{host}",le="{bound}"}}', 'values': f'0+{n}x10'})
        series.append({'series': f'caddy_http_request_duration_seconds_count{{job="caddy",handler="{handler}",host="{host}"}}', 'values': '0+10x10'})
legacy = list(series)
for route, n in [('/v1/sync', 10), ('/metrics', 1000), ('/health', 1000), ('/idle', 0)]:
    for bound in ['0.1', '1.0', '+Inf']:
        legacy.append({'series': f'clumsies_http_request_duration_seconds_bucket{{job="server",route="{route}",le="{bound}"}}', 'values': f'0+{n}x10'})
    legacy.append({'series': f'clumsies_http_request_duration_seconds_count{{job="server",route="{route}"}}', 'values': f'0+{n}x10'})
    legacy.append({'series': f'clumsies_http_requests_total{{job="server",route="{route}",status="200"}}', 'values': f'0+{n}x10'})
legacy.append({'series': 'clumsies_http_requests_in_flight{job="server"}', 'values': '4x10'})
checks = []


def expect(checks, expr, value):
    checks.append({'expr': expr, 'eval_time': '10m', 'exp_samples': [{'labels': '{}', 'value': value}]})


latency = panel(web, 1)['targets'][2]['expr']
expect(checks, expand(latency, site='docs.clumsies.ai'), 4.975)
expect(checks, expand(latency, site='app.clumsies.ai'), 0.099)
expect(checks, expand(panel(web, 2)['targets'][0]['expr']), 50)
success_tail = next(t['expr'] for t in panel(api, 1)['targets'] if 'histogram_quantile(0.99,' in t['expr'])
# Unclassified history must not enter present-contract throughput, latency or concurrency.
for id in (1, 2, 3, 4, 9, 20, 22, 23, 24):
    checks += [{'expr': expand(t['expr']), 'eval_time': '10m', 'exp_samples': []}
               for t in panel(api, id)['targets']]
checks += [{'expr': expand(t['expr']), 'eval_time': '10m', 'exp_samples': []}
           for id in (22, 23, 24, 25, 26, 27) for t in panel(overview, id)['targets']]
checks.append({'expr': '(' + panel(overview, 21)['targets'][0]['expr'] + ') == 1',
               'eval_time': '10m', 'exp_samples': []})
expect(checks, panel(overview, 31)['targets'][0]['expr'], -1)
# Every actual query must parse, including folded products and new infrastructure.
for path in (root / 'grafana/dashboards').glob('*.json'):
    if '.zh.' in path.name:
        continue
    dashboard = json.loads(path.read_text())
    for top in dashboard['panels']:
        for p in [top] + top.get('panels', []):
            if p.get('datasource', {}).get('type') != 'prometheus':
                continue
            for t in p['targets']:
                checks.append({'expr': f'({expand(t["expr"])}) and on() (vector(0) > 0)', 'eval_time': '10m', 'exp_samples': []})
new_series = list(series)
for method, status, status_class, n in [('GET', '200', '2xx', 10), ('GET', '599', '5xx', 2), ('POST', '200', '2xx', 20)]:
    for bound in ['0.1', '1.0', '+Inf']:
        value = n if status_class == '2xx' or bound == '+Inf' else 0
        new_series.append({'series': f'clumsies_http_request_duration_seconds_bucket{{job="server",route="/v1/sync",method="{method}",status_class="{status_class}",le="{bound}"}}', 'values': f'0+{value}x10'})
    new_series.append({'series': f'clumsies_http_request_duration_seconds_count{{job="server",route="/v1/sync",method="{method}",status_class="{status_class}"}}', 'values': f'0+{n}x10'})
    new_series.append({'series': f'clumsies_http_requests_total{{job="server",route="/v1/sync",method="{method}",status="{status}"}}', 'values': f'0+{n}x10'})
new_series += [
    {'series': 'clumsies_http_business_requests_in_flight{job="server",route="/v1/sync",method="GET"}', 'values': '2x10'},
    {'series': 'clumsies_http_requests_in_flight{job="server"}', 'values': '100x10'},
    {'series': 'clumsies_http_business_requests_started_total{job="server",route="/v1/sync",method="GET"}', 'values': '0+14x10'},
    {'series': 'clumsies_http_business_requests_terminated_total{job="server",route="/v1/sync",method="GET",outcome="response"}', 'values': '0+12x10'},
    {'series': 'clumsies_http_business_requests_terminated_total{job="server",route="/v1/sync",method="GET",outcome="cancelled_or_aborted"}', 'values': '0+2x10'},
]
for operation, n in [('session', 10), ('other_query', 1000)]:
    for bound in ['0.1', '1.0', '+Inf']:
        count = n if operation == 'session' or bound != '0.1' else 0
        new_series.append({'series': f'clumsies_db_pool_acquire_duration_seconds_bucket{{job="server",operation="{operation}",outcome="acquired",le="{bound}"}}', 'values': f'0+{count}x10'})
    new_series.append({'series': f'clumsies_db_pool_acquire_duration_seconds_count{{job="server",operation="{operation}",outcome="acquired"}}', 'values': f'0+{n}x10'})
    new_series.append({'series': f'clumsies_db_pool_acquires_total{{job="server",operation="{operation}",outcome="acquired"}}', 'values': f'0+{n}x10'})
    new_series.append({'series': f'clumsies_db_pool_acquires_in_flight{{job="server",operation="{operation}"}}', 'values': ('2' if operation == 'session' else '100') + 'x10'})
# Health and metrics traffic has the current schema but remains outside business scope.
for route in ('/metrics', '/health'):
    for bound in ('0.1', '1.0', '+Inf'):
        new_series.append({'series': f'clumsies_http_request_duration_seconds_bucket{{job="server",route="{route}",method="GET",status_class="2xx",le="{bound}"}}', 'values': '0+1000x10'})
    new_series.append({'series': f'clumsies_http_request_duration_seconds_count{{job="server",route="{route}",method="GET",status_class="2xx"}}', 'values': '0+1000x10'})
    new_series.append({'series': f'clumsies_http_requests_total{{job="server",route="{route}",method="GET",status="200"}}', 'values': '0+1000x10'})
for bound in ('0.1', '1.0', '+Inf'):
    new_series.append({'series': f'clumsies_http_request_duration_seconds_bucket{{job="server",route="/idle",method="GET",status_class="2xx",le="{bound}"}}', 'values': '0x10'})
new_series.append({'series': 'clumsies_http_request_duration_seconds_count{job="server",route="/idle",method="GET",status_class="2xx"}', 'values': '0x10'})
new_series.append({'series': 'clumsies_http_requests_total{job="server",route="/idle",method="GET",status="200"}', 'values': '0x10'})
new_checks = []
expect(new_checks, 'sum(' + panel(infrastructure, 6)['targets'][0]['expr'] + ')', 0.095)
expect(new_checks, 'sum(' + panel(infrastructure, 7)['targets'][0]['expr'] + ')', 10 / 60)
expect(new_checks, 'sum(' + panel(infrastructure, 8)['targets'][0]['expr'] + ')', 2)
expect(new_checks, expand(success_tail, method='GET'), 0.099)
expect(new_checks, expand(panel(api, 2)['targets'][0]['expr'], method='GET'), 60)
expect(new_checks, expand(panel(api, 2)['targets'][1]['expr'], method='GET'), 50)
expect(new_checks, expand(panel(api, 2)['targets'][0]['expr'], method='POST'), 100)
expect(new_checks, expand(panel(api, 20)['targets'][0]['expr'], method='GET'), 100 * 2 / 12)
expect(new_checks, expand(panel(api, 22)['targets'][0]['expr'], method='GET'), 10)
expect(new_checks, 'sum(' + panel(overview, 27)['targets'][0]['expr'] + ')', 2)
new_checks.append({'expr': expand(success_tail, route='/idle'), 'eval_time': '10m', 'exp_samples': []})
expect(new_checks, expand(panel(api, 2)['targets'][0]['expr'], route='/idle'), 0)
# Coexisting unclassified history cannot inflate current samples or introduce extra series.
mixed = list({item['series']: item for item in legacy + new_series}.values())
# Large, fast error traffic must not reduce the successful latency distribution.
fast_failures = []
for item in new_series:
    changed = dict(item)
    labels = item['series']
    if 'route="/v1/sync"' in labels and 'method="GET"' in labels:
        if 'status_class="2xx"' in labels and 'le="0.1"' in labels:
            changed['values'] = '0x10'
        elif 'status_class="5xx"' in labels or 'status="599"' in labels:
            changed['values'] = '0+200x10'
    fast_failures.append(changed)
fast_checks = []
expect(fast_checks, expand(success_tail, method='GET'), 0.991)
# A failed scrape must not leave the five-minute histogram looking current.
down = [dict(s, values='0x10') if s['series'].startswith('up{job="server"') else s for s in new_series]
down_checks = [{'expr': expand(t['expr']), 'eval_time': '10m', 'exp_samples': []}
               for id in (1, 2, 3, 4, 9, 20, 22, 23, 24) for t in panel(api, id)['targets']]
down_checks += [{'expr': t['expr'], 'eval_time': '10m', 'exp_samples': []}
                for id in (4, 6, 7, 8) for t in panel(infrastructure, id)['targets']]
with tempfile.TemporaryDirectory() as temp:
    f = Path(temp) / 'queries.json'
    f.write_text(json.dumps({'evaluation_interval': '1m', 'fuzzy_compare': True, 'tests': [
        {'name': 'unclassified history is excluded', 'interval': '1m', 'input_series': legacy, 'promql_expr_test': checks},
        {'name': 'classified methods failures and business concurrency', 'interval': '1m', 'input_series': new_series, 'promql_expr_test': new_checks},
        {'name': 'current schema is isolated from historical series', 'interval': '1m', 'input_series': mixed, 'promql_expr_test': new_checks},
        {'name': 'fast failures do not improve successful latency', 'interval': '1m', 'input_series': fast_failures, 'promql_expr_test': fast_checks},
        {'name': 'unhealthy scrape is not current success', 'interval': '1m', 'input_series': down, 'promql_expr_test': down_checks},
    ]}))
    f.chmod(0o644)
    docker('run', '--rm', '--network', 'none', '-v', f'{f}:/tests.json:ro', '--entrypoint', '/bin/promtool', 'prom/prometheus:latest', 'test', 'rules', '/tests.json')

# Run the shipped Caddy routes and Alloy pipeline with isolated dependencies.
# Only replace TLS/listener and backend fixture details; never use the user's data.
name = 'clumsies-request-test-' + uuid.uuid4().hex[:10]
containers = []


def start(service, image, *args, mounts=(), ports=()):
    container = name + '-' + service
    command = ['create', '--name', container, '--network', name, '--network-alias', service,
               '--label', 'clumsies.observability.test=' + name,
               '--label', 'com.docker.compose.service=' + service]
    for path, target in mounts:
        command += ['-v', f'{path}:{target}:ro']
    for port in ports:
        command += ['-p', f'127.0.0.1::{port}']
    docker(*command, image, *args)
    containers.append(container)
    docker('start', container)
    return container


def address(container, port):
    return 'http://' + docker('port', container, str(port)).splitlines()[0]


try:
    docker('network', 'create', name)
    with tempfile.TemporaryDirectory() as temp:
        temp = Path(temp)
        config = (root.parent / 'Caddyfile').read_text()
        for host in ['app.clumsies.ai', 'docs.clumsies.ai', 'clumsies.ai', 'www.clumsies.ai']:
            config = config.replace('\n' + host + ' {', '\nhttp://' + host + ' {')
        (temp / 'Caddyfile').write_text(config)
        (temp / 'index.html').write_text('test website')
        # Larger than the socket send buffer, so delaying the reader produces a slow website transfer.
        (temp / 'large.bin').write_bytes(b'x' * (16 * 1024 * 1024))
        (temp / 'server.py').write_text('''import json,time
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
class Handler(BaseHTTPRequestHandler):
 def do_GET(self):
  request_id=self.headers.get("X-Request-ID")
  elapsed=1200 if self.path.startswith("/slow") else 2
  if elapsed==1200: time.sleep(1.2)
  print(json.dumps({"fields":{"message":"http request completed","duration_ms":elapsed,"status":200},"span":{"route":"/slow" if elapsed==1200 else "/v1/sync","request_id":request_id,"client_request_id":self.headers.get("X-Clumsies-Request-ID","missing")}}),flush=True)
  self.send_response(200);self.send_header("X-Request-ID",request_id or "missing");self.end_headers();self.wfile.write(b"ok")
 def log_message(self,*args): pass
ThreadingHTTPServer(("0.0.0.0",8080),Handler).serve_forever()
''')
        alloy = (root / 'alloy/config.alloy').read_text().replace('discovery.docker "containers" {', 'discovery.docker "containers" {\n  filter {\n    name = "label"\n    values = ["clumsies.observability.test=' + name + '"]\n  }')
        (temp / 'config.alloy').write_text(alloy)
        loki = start('loki', 'grafana/loki:latest', '-config.file=/etc/loki/loki-config.yml', mounts=[(root / 'loki/loki-config.yml', '/etc/loki/loki-config.yml')], ports=[3100])
        loki_url = address(loki, 3100)
        wait_for(lambda: get(loki_url + '/ready'), 'Loki readiness')
        start('server', 'python:3-alpine', 'python', '-u', '/server.py', mounts=[(temp / 'server.py', '/server.py')])
        caddy = start('caddy', 'caddy:2-alpine', 'caddy', 'run', '--config', '/etc/caddy/Caddyfile', mounts=[(temp / 'Caddyfile', '/etc/caddy/Caddyfile'), (temp, '/srv/docs'), (temp, '/srv/www')], ports=[80, 2019])
        edge_url = address(caddy, 80)
        metrics_url = address(caddy, 2019) + '/metrics'
        wait_for(lambda: get(metrics_url), 'Caddy readiness')
        collector = start('alloy', 'grafana/alloy:latest', 'run', '--server.http.listen-addr=0.0.0.0:12345', '/etc/alloy/config.alloy', mounts=[(temp / 'config.alloy', '/etc/alloy/config.alloy'), (Path('/var/run/docker.sock'), '/var/run/docker.sock')], ports=[12345])
        wait_for(lambda: get(address(collector, 12345) + '/-/ready'), 'Alloy readiness')
        ids = {}
        client_ids = {}
        for host, path in [('app.clumsies.ai', '/v1/sync'), ('app.clumsies.ai', '/slow'), ('docs.clumsies.ai', '/large.bin'), ('clumsies.ai', '/friendly-page'), ('www.clumsies.ai', '/')]:
            headers = {'Host': host, 'Authorization': 'Bearer do-not-log', 'Cookie': 'secret=do-not-log'}
            if path == '/slow':
                client_ids[path + host] = 'client_' + uuid.uuid4().hex
                headers['X-Clumsies-Request-ID'] = client_ids[path + host]
            req = urllib.request.Request(edge_url + path + '?token=do-not-log', headers=headers)
            # Do not follow the www redirect to the public internet.
            class NoRedirect(urllib.request.HTTPRedirectHandler):
                def redirect_request(self, *args):
                    return None
            opener = urllib.request.build_opener(NoRedirect)
            try:
                response = opener.open(req, timeout=20)
            except urllib.error.HTTPError as error:
                assert error.code == 301
                response = error
            with response:
                ids[path + host] = response.headers['X-Request-ID']
                if path == '/large.bin':
                    time.sleep(1.3)  # Deliberately hold the reader to simulate a slow transfer.
                response.read()
        def access_logs_ready():
            output = docker('logs', caddy)
            return output if output.count('"request_id"') >= 5 else None

        raw = wait_for(access_logs_ready, 'all access logs')
        assert 'do-not-log' not in raw
        logs = [json.loads(line) for line in raw.splitlines() if '"request_id"' in line]
        assert {x['site'] for x in logs} == {'app.clumsies.ai', 'docs.clumsies.ai', 'clumsies.ai', 'www.clumsies.ai'}
        assert all('?' not in x['path'] and 'headers' not in x['request'] for x in logs)
        assert next(x for x in logs if x['site'] == 'clumsies.ai')['path'] == '/friendly-page'
        assert next(x for x in logs if x['path'] == '/large.bin')['duration'] > 1000
        assert next(x for x in logs if x['path'] == '/v1/sync')['duration'] < 1000
        metrics = get(metrics_url).decode()
        assert 'host="docs.clumsies.ai"' in metrics and 'host="app.clumsies.ai"' in metrics
        for host, expected in [('app.clumsies.ai', 2), ('docs.clumsies.ai', 1), ('clumsies.ai', 1), ('www.clumsies.ai', 1)]:
            counts = [float(line.rsplit(' ', 1)[1]) for line in metrics.splitlines()
                      if line.startswith('caddy_http_request_duration_seconds_count{')
                      and f'host="{host}"' in line and 'handler="subroute"' in line]
            assert sum(counts) == expected, (host, counts)

        def query(expr):
            url = loki_url + '/loki/api/v1/query_range?' + urllib.parse.urlencode({'query': expr, 'limit': 1000})
            return json.loads(get(url))['data']['result']

        slow_server = expand(panel(api, 5)['targets'][0]['expr'])
        slow_site = expand(panel(web, 5)['targets'][0]['expr'])
        wait_for(lambda: query(slow_server), 'backend slow request in Loki')
        wait_for(lambda: query(slow_site), 'website slow request in Loki')
        derived = (root / 'grafana/provisioning/datasources/loki.yml').read_text()
        patterns = dict(re.findall(r"- name: (\w+)\s+matcherRegex: '(.+)'", derived))
        pattern = patterns['Request']
        trace_id = '9f' * 16
        assert re.search(patterns['Trace'], json.dumps({'fields': {'trace_id': trace_id}})).group(1) == trace_id
        assert not re.search(patterns['Trace'], json.dumps({'fields': {'trace_id': ''}}))
        assert all(re.search(pattern, json.dumps(line)).group(1) == line['request_id'] for line in logs)
        # A derived request link must find both edge and backend, without joining unrelated requests.
        request_id = ids['/slowapp.clumsies.ai']
        def correlated():
            result = query(expand(panel(api, 7)['targets'][0]['expr'], request_id=request_id))
            return result if {x['stream']['service'] for x in result} == {'caddy', 'server'} else None

        wait_for(correlated, 'request correlation across both services')
        assert query(expand(panel(api, 7)['targets'][0]['expr'])) == []  # Empty ID must not scan all logs.
        assert query(expand(panel(api, 7)['targets'][0]['expr'], request_id=request_id[:-1])) == []
        assert query(expand(panel(api, 7)['targets'][0]['expr'], request_id='missing')) == []
        client_id = client_ids['/slowapp.clumsies.ai']
        client_logs = query(expand(panel(api, 7)['targets'][0]['expr'], request_id=client_id))
        assert {entry['stream']['service'] for entry in client_logs} == {'server'}
        assert all(json.loads(line)['span']['request_id'] == request_id for entry in client_logs for _, line in entry['values'])
        assert query(expand(panel(api, 7)['targets'][0]['expr'], request_id=client_id[:-1])) == []
        for dashboard in (api, web):
            for log_panel in dashboard['panels']:
                if log_panel['type'] == 'logs':
                    expr = expand(log_panel['targets'][0]['expr'], request_id=request_id)
                    query(expr)  # Execute every shipped LogQL query against real Loki.
        collector_metrics = get(address(collector, 12345) + '/metrics').decode()
        assert 'loki_write_sent_entries_total' in collector_metrics
        print('Request isolation, slow site transfer, log redaction, ingestion, correlation and LogQL passed.')
finally:
    for container in reversed(containers):
        subprocess.run(['docker', 'rm', '-f', container], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(['docker', 'network', 'rm', name], check=True, stdout=subprocess.DEVNULL)
