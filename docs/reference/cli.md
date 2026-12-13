# Command line

The examples assume `clumsies` is on PATH with `clumsiesd` beside it. From source use `target/debug/clumsies` or its Windows `.exe`. Run `clumsies <command> --help` for flags. Add `--json` for compact output. Check the exit code and stderr on errors.

## Connect and inspect

```sh
clumsies status
clumsies login --email you@example.com
clumsies list portrait
clumsies list search --search 'comparison' --limit 20
clumsies list experiences
clumsies sync
```

Replace the example address and enter the six-digit code when prompted. Alternatively run `clumsies login --provider google` or `clumsies login --provider github` and open the link on this computer. The first successful sign-in registers your account. Use the same method on every device. `status` starts the daemon on demand. `logout` clears the local credential and attempts to revoke the server session. `stop` terminates the daemon. A later client can restart it.
