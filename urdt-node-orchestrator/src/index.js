import { compile_and_validate, transpile_pattern } from '../native/urdt-wasm/urdt_core_rs.js';
import pc from 'picocolors';

console.log(pc.cyan('\n[URDT System Diagnostic Active]'));

const validation = JSON.parse(compile_and_validate('^(?P<year>\\d{4})$', 'python'));
console.log(pc.green('Validate:'), validation.isValid ? 'valid' : validation.error);

const transpiled = JSON.parse(transpile_pattern('(?P<year>\\d{4})(?P=year)', 'python', 'javascript'));
console.log(pc.green('Transpile python -> javascript:'), transpiled.ok ? transpiled.pattern : transpiled.error);

const broken = JSON.parse(compile_and_validate('(ab', 'javascript'));
console.log(pc.yellow('Invalid pattern error:'), broken.error);
