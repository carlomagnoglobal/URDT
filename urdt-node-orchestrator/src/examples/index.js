// The example library: original patterns by category and use case. Each category
// is a JSON file beside this module. tests/examples.test.js runs every example on
// its own flavor's engine, and support.json records how the other flavors do.
import { readFileSync, readdirSync } from 'node:fs';

/** validate: whole values, one per line. extract: fields. find: occurrences. split: separators or tokens. */
export const USES = Object.freeze(['validate', 'extract', 'find', 'split']);

const read = (name) => JSON.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));
const files = readdirSync(new URL('.', import.meta.url)).filter((f) => f.endsWith('.json') && f !== 'support.json').sort();
const support = (() => {
  try {
    return read('support.json');
  } catch (err) {
    if (err.code === 'ENOENT') return {};
    throw err;
  }
})();

const categories = files.map(read);
export const EXAMPLE_CATEGORIES = Object.freeze(categories.map((c) => Object.freeze({ id: c.category, title: c.title })));
const EXAMPLES = categories.flatMap((c) => c.examples.map((e) => Object.freeze({
  ...e,
  category: c.category,
  // Flavors that give other matches than the source, and those that cannot express the pattern.
  differs: support[e.id]?.differs ?? [],
  unsupported: support[e.id]?.unsupported ?? [],
})));

/** Examples filtered by category id, use, and words looked up in the id, title, note and pattern. */
export function listExamples({ category, use, search } = {}) {
  const words = (search ?? '').toLowerCase().split(/\s+/).filter(Boolean);
  return EXAMPLES.filter((e) => {
    if (category && e.category !== category) return false;
    if (use && e.use !== use) return false;
    const text = `${e.id} ${e.title} ${e.note} ${e.pattern}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

export const getExample = (id) => EXAMPLES.find((e) => e.id === id) ?? null;
