/**
 * The copy count Print uses (SRD §6.2): starts at the default from
 * Settings and stays as the operator sets it while reviewing.
 */
export class Copies {
  count = $state(1);
  max = $state(99);
  /** The default it started from; a new default from Settings resets it. */
  private from: number | null = null;

  /** Follows Settings: a changed default starts the count again. */
  configure(defaultCount: number, max: number) {
    this.max = Math.max(1, max);
    if (defaultCount !== this.from) {
      this.from = defaultCount;
      this.set(defaultCount);
    } else this.set(this.count);
  }

  set(n: number) {
    this.count = Math.min(Math.max(1, Math.round(n)), this.max);
  }

  /** `+`/`=` up, `-` down, `1`–`9` directly; whether the key was used. */
  key(key: string): boolean {
    if (key === "+" || key === "=") this.set(this.count + 1);
    else if (key === "-") this.set(this.count - 1);
    else if (/^[1-9]$/.test(key)) this.set(Number(key));
    else return false;
    return true;
  }
}
