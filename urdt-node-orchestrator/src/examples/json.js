// The example library read from the JSON files beside this module.
import { readFileSync, readdirSync } from 'node:fs';

const read = (name) => JSON.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));

/** What a search looks in. */
export const searchText = (e) => `${e.id} ${e.title} ${e.note} ${e.pattern}`.toLowerCase();

export function jsonLibrary() {
  const files = readdirSync(new URL('.', import.meta.url)).filter((f) => f.endsWith('.json') && f !== 'support.json').sort();
  let support = {};
  try {
    support = read('support.json');
  } catch (err) {
    if (err.code !== 'ENOENT') throw err;
  }
  const categories = files.map(read);
  const examples = categories.flatMap((c) => c.examples.map((e) => Object.freeze({
    ...e,
    category: c.category,
    // Flavors that give other matches than the source, and those that cannot express the pattern.
    differs: support[e.id]?.differs ?? [],
    unsupported: support[e.id]?.unsupported ?? [],
  })));
  return {
    categories: categories.map((c) => ({ id: c.category, title: c.title })),
    list: ({ category, use, words }) => examples.filter((e) => {
      if (category && e.category !== category) return false;
      if (use && e.use !== use) return false;
      const text = searchText(e);
      return words.every((w) => text.includes(w));
    }),
    get: (id) => examples.find((e) => e.id === id) ?? null,
  };
}
