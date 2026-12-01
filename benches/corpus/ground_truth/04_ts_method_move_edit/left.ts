export class Scheduler {
  private queue: string[] = [];

  enqueue(task: string): void {
    if (!task) throw new Error("empty");
    this.queue.push(task);
  }

  drain(): string[] {
    const out = [...this.queue];
    this.queue.length = 0;
    return out;
  }
}
