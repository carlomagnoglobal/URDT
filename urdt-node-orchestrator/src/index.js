import { compile_and_validate, transpile_pattern, match_pattern } from '../native/urdt-wasm/urdt_core_rs.js';
import pc from 'picocolors';

console.log(pc.cyan('\n[URDT System Diagnostic Active]'));

const validation = JSON.parse(compile_and_validate('^(?P<year>\\d{4})$', 'python'));
console.log(pc.green('Validate:'), validation.isValid ? 'valid' : validation.error);

const transpiled = JSON.parse(transpile_pattern('(?P<year>\\d{4})(?P=year)', 'python', 'javascript'));
console.log(pc.green('Transpile python -> javascript:'), transpiled.ok ? transpiled.pattern : transpiled.error);

// Matching runs in linear time (regex crate); timing lives here because wasm has no clock.
const started = performance.now();
const result = JSON.parse(match_pattern('(?<year>\\d{4})-(?<month>\\d{2})', '', 'Released 2024-05 and 2025-11.'));
result.metrics = { executionTimeMs: Number((performance.now() - started).toFixed(3)) };
console.log(pc.green('Match:'), JSON.stringify(result, null, 2));

const broken = JSON.parse(compile_and_validate('(ab', 'javascript'));
console.log(pc.yellow('Invalid pattern error:'), broken.error);
