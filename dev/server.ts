// Use an explicitly supplied database as-is. Otherwise start only the local
// database. Running the server here keeps its logs and termination visible.
const env = process.env;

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
