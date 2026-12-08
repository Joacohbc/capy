// Command registry shared by keybindings, the palette (S3) and plugins (S11).

import { commandAvailable } from "@/commands/availability.js";

export class CommandRegistry {
  #commands = new Map();

  register(id, title, run) {
    if (!commandAvailable(id)) return () => {};
    this.#commands.set(id, { id, title, run });
    return () => this.#commands.delete(id);
  }

  has(id) {
    return this.#commands.has(id);
  }

  run(id, ...args) {
    const command = this.#commands.get(id);
    if (!command) return false;
    Promise.resolve(command.run(...args)).catch((e) => console.error(`command ${id} failed`, e));
    return true;
  }

  list() {
    return [...this.#commands.values()];
  }
}
