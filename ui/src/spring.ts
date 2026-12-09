/** Critically-damped-by-default spring, parameterised like Apple's (damping ratio, response in s). */
export class Spring {
  value: number;
  target: number;
  velocity = 0;
  private k!: number;
  private c!: number;

  constructor(initial = 0, { damping = 1, response = 0.4 } = {}) {
    this.value = initial;
    this.target = initial;
    this.configure(response, damping);
  }

  /** Re-parameterise mid-flight (value and velocity are preserved, so motion stays continuous). */
  configure(response: number, damping: number) {
    const omega = (2 * Math.PI) / response;
    this.k = omega * omega;
    this.c = 2 * damping * omega;
  }

  /** Jump straight to a value with no velocity (snapping a control to its measured position). */
  snap(v: number) {
    this.value = v;
    this.target = v;
    this.velocity = 0;
  }

  /** Advances by dt seconds (sub-stepped for stability). Returns the new value. */
  step(dt: number): number {
    const steps = Math.max(1, Math.ceil(dt / (1 / 240)));
    const h = dt / steps;
    for (let i = 0; i < steps; i++) {
      const a = -this.k * (this.value - this.target) - this.c * this.velocity;
      this.velocity += a * h;
      this.value += this.velocity * h;
    }
    return this.value;
  }

  get settled(): boolean {
    return (
      Math.abs(this.value - this.target) < 1e-3 &&
      Math.abs(this.velocity) < 1e-3
    );
  }
}
