// The example library: original patterns by category and use case. Each category
// is a JSON file beside this module. tests/examples.test.js runs every example on
// its own flavor's engine, and support.json records how the other flavors do.
//
// Where URDT_EXAMPLES_DB names a SQLite file (the Docker image does this), the
// examples are kept there instead: filled from those files, and editable.
import { jsonLibrary } from './json.js';
import { sqliteLibrary } from './sqlite.js';

/** validate: whole values, one per line. extract: fields. find: occurrences. split: separators or tokens. */
export const USES = Object.freeze(['validate', 'extract', 'find', 'split']);

const file = process.env.URDT_EXAMPLES_DB;
const library = file ? sqliteLibrary(file) : jsonLibrary();

export const EXAMPLE_CATEGORIES = Object.freeze(library.categories.map((c) => Object.freeze(c)));

/** Examples filtered by category id, use, and words looked up in the id, title, note and pattern. */
export function listExamples({ category, use, search } = {}) {
  const words = (search ?? '').toLowerCase().split(/\s+/).filter(Boolean);
  return library.list({ category, use, words });
}

export const getExample = (id) => library.get(id);

/** Only the SQLite library can be changed. */
export const examplesEditable = Boolean(library.editable);
export const removedExamples = () => library.removed?.() ?? [];
export const saveExample = (example) => library.save(example);
export const removeExample = (id) => library.remove(id);
export const restoreExample = (id) => library.restore(id);
