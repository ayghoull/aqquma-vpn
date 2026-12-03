export const hasExited = (child) =>
  child.exitCode !== null || child.signalCode !== null;
export async function stopChild(child, timeoutMs = 4000) {
  if (!child || hasExited(child)) return;
  let timer;
  const terminated = new Promise((resolve) =>
    child.once("exit", () => resolve(true)),
  );
  child.kill();
  try {
    const finished = await Promise.race([
      terminated,
      new Promise((resolve) => {
        timer = setTimeout(() => resolve(false), timeoutMs);
      }),
    ]);
    if (!finished || !hasExited(child))
      throw Error("Test core failed to terminate");
  } finally {
    clearTimeout(timer);
  }
}
