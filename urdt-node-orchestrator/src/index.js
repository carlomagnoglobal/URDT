import { compile_and_validate } from '../native/urdt-wasm/urdt_core_rs.js';
import pc from 'picocolors';

console.log(pc.cyan('\n[URDT System Diagnostic Active]'));
const result = compile_and_validate('^[A-Z]+$', 'javascript');
console.log(pc.green('WASM Subsystem Hook Success! Raw Output:'), result);
