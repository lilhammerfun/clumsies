// Use an explicitly supplied database as-is. Otherwise start only the local
// database. Running the server here keeps its logs and termination visible.
const env = process.env;
const managedDatabase = !env.DATABASE_URL;

if (!env.DATABASE_URL) {
  const infra = Bun.spawn(["docker", "compose", "up", "--wait", "-d", "postgres"], {
    stdout: "inherit",
    stderr: "inherit",
  });
  const result = await infra.exited;
  if (result !== 0) process.exit(result);

  const url = new URL("postgres://127.0.0.1");
  url.port = env.CLUMSIES_DB_PORT || "55432";
  url.username = env.CLUMSIES_DB_USER || "clumsies";
  url.password = env.CLUMSIES_DB_PASSWORD || "clumsies";
  url.pathname = encodeURIComponent(env.CLUMSIES_DB_NAME || "clumsies");
  env.DATABASE_URL = url.href;
}
env.CLUMSIES_SERVER_ADDR ||= "127.0.0.1:" + (env.CLUMSIES_SERVER_PORT || "8080");

env.CLUMSIES_PUBLIC_ORIGIN ||= "http://" + env.CLUMSIES_SERVER_ADDR;

// No delivery to real addresses or OTPs in server logs during development.
if (managedDatabase && env.CLUMSIES_SERVER_ADDR.startsWith("127.0.0.1:") &&
    env.CLUMSIES_PUBLIC_ORIGIN === "http://" + env.CLUMSIES_SERVER_ADDR &&
    !env.RESEND_API_KEY && !env.CLUMSIES_EMAIL_FROM && !env.CLUMSIES_EMAIL_CODE_SECRET &&
    !env.CLUMSIES_DEV_MAIL_PORT) {
  const path = "/" + crypto.randomUUID();
  let last = "";
  let expires = 0;
  const inbox = Bun.serve({
    hostname: "127.0.0.1", port: 0,
    fetch: async (request) => {
      const url = new URL(request.url);
      if (url.hostname !== "127.0.0.1") return new Response(null, {status: 404});
      if (request.method === "POST" && url.pathname === "/emails" &&
          request.headers.get("authorization") === "Bearer local") {
        const message = await request.json();
        last = message.text;
        expires = Date.now() + 600000;
        return Response.json({id: crypto.randomUUID()});
      }
      if (url.pathname !== path) return new Response(null, {status: 404});
      return new Response(Date.now() < expires ? last : "发送验证码后刷新此页。", {
        headers: {"Cache-Control":"no-store","Content-Type":"text/plain; charset=UTF-8"},
      });
    },
  });
  env.CLUMSIES_DEV_MAIL_PORT = String(inbox.port);
  console.info("Local development inbox (latest message only): http://127.0.0.1:" + inbox.port + path);
}

const server = Bun.spawn(["cargo", "run", "--locked", "-p", "server", "--bin", "clumsies-server"], {
  env,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
});
for (const sig of ["SIGINT", "SIGTERM"] as const) {
  process.on(sig, () => server.kill(sig));
}
process.exit(await server.exited);
