export class Scheduler {
  private queue: string[] = [];

  drain(): string[] {
    const out = [...this.queue];
    this.queue.length = 0;
    return out;
  }

  enqueue(task: string): void {
    if (!task.trim()) throw new Error("empty");
    this.queue.push(task);
  }
}
