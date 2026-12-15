// Only the newest request may act on its answer. Each `begin` retires every
// earlier one; `cancel` retires them all (for example when a new gesture or
// search starts).
export function createLatest() {
  let newest = 0;
  return {
    begin: () => ++newest,
    current: (token: number) => token === newest,
    cancel: () => { newest++; },
  };
}
