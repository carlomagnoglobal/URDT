// Spec §6.2 "streaming explanations": a structural breakdown of the pattern,
// readable by people and by Claude. The Rust core builds the tree; this file
// renders it as text.
import { explain_pattern } from '../native/urdt-wasm/urdt_core_rs.js';

const MAX_TEXT_COLUMN = 40;

/** The explanation as data: { ok, pattern, flavor, flags, parts } or { ok: false, error }. */
export function explainPattern(pattern, flavor = 'javascript', flags = '') {
  return JSON.parse(explain_pattern(pattern, flavor, flags));
}

/**
 * Render an explanation as an indented tree. Each line shows the part of the
 * pattern and what it matches; notes on other flavors follow on "↳" lines.
 *
 *   (?<y>\d{4})-(?<m>\d{2})   [pcre2]
 *   ├─ (?<y>\d{4})   capture group 1, named "y"
 *   │  └─ \d{4}      a digit (any script), exactly 4 times
 *   │                ↳ \d: ASCII 0-9 only in javascript, ...
 */
export function renderExplanation(explanation) {
  if (!explanation.ok) {
    const { message, index } = explanation.error;
    return `cannot explain: ${message} (at ${index})`;
  }
  const rows = [];
  const walk = (nodes, prefix) => {
    nodes.forEach((node, i) => {
      const last = i === nodes.length - 1;
      rows.push({ lead: `${prefix}${last ? '└─ ' : '├─ '}`, node, below: `${prefix}${last ? '   ' : '│  '}` });
      walk(node.children ?? [], `${prefix}${last ? '   ' : '│  '}`);
    });
  };
  walk(explanation.parts, '');

  const width = Math.min(MAX_TEXT_COLUMN, Math.max(0, ...rows.map((r) => r.lead.length + r.node.text.length)));
  const flags = explanation.flags ? ` flags: ${explanation.flags}` : '';
  const lines = [`${explanation.pattern}   [${explanation.flavor}${flags}]`];
  for (const { lead, node, below } of rows) {
    const left = `${lead}${node.text}`;
    const gap = left.length < width ? ' '.repeat(width - left.length) : '';
    lines.push(`${left}${gap}   ${node.description}`);
    const noteIndent = below.length < width ? ' '.repeat(width - below.length) : '';
    for (const note of node.notes ?? []) lines.push(`${below}${noteIndent}   ↳ ${note}`);
  }
  return lines.join('\n');
}
