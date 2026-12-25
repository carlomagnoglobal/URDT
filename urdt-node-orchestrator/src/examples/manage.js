// Adding and changing examples: checks what was sent, then runs it so the stored
// matches and flavor support are measured, never typed in.
import { FLAG_SUPPORT, FLAVORS } from '../engines/common.js';
import { evaluateExample } from './evaluate.js';
import { EXAMPLE_CATEGORIES, USES } from './index.js';

const LIMITS = { title: 120, note: 1_000, pattern: 10_000, text: 100_000 };

/** Returns { example } ready to store, or { problem }. */
export async function prepareExample(input) {
  if (input === null || typeof input !== 'object' || Array.isArray(input)) return { problem: 'an example must be a JSON object' };
  const { id, title, category, use, flavor, pattern, text, note = '', flags = '' } = input;
  if (typeof id !== 'string' || !/^[a-z0-9][a-z0-9-]{0,63}$/.test(id)) return { problem: 'id: use up to 64 lower-case letters, digits and hyphens' };
  for (const [key, value] of Object.entries({ title, pattern, text, note })) {
    if (typeof value !== 'string' || value.length > LIMITS[key]) return { problem: `${key}: a string of at most ${LIMITS[key]} characters` };
  }
  if (!title.trim() || !pattern) return { problem: 'title and pattern are required' };
  if (!EXAMPLE_CATEGORIES.some((c) => c.id === category)) return { problem: 'unknown category' };
  if (!USES.includes(use)) return { problem: `use must be one of ${USES.join(', ')}` };
  if (!FLAVORS.includes(flavor)) return { problem: 'unknown flavor' };
  if (typeof flags !== 'string' || [...flags].some((f) => !FLAG_SUPPORT[flavor].has(f))) return { problem: `${flavor} does not support the flags '${flags}'` };

  const { error, matches, differs, unsupported } = await evaluateExample({ pattern, flags, flavor, text });
  if (error) return { problem: `${flavor} rejects the pattern: ${error}` };
  return { example: { id, title: title.trim(), use, flavor, pattern, flags, text, matches, note, category, differs, unsupported } };
}
