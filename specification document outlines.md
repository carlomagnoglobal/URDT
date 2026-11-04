This specification document outlines URDT (Universal Regex Designer & Tester), a unified, engine-agnostic Regular Expression workspace built for Claude Code and cloud environments. It utilizes Node.js to handle multithreaded engine execution via native wrappers, WebAssembly (WASM), and an interactive terminal/API interface.

Specification Document: Project URDT (Universal Regex Designer & Tester)

Target Environment: Claude Code (CLI) / Cloud Architecture
Runtime: Node.js (v20+)
Status: Draft Specification

1. Executive Summary & Objective

Regular expression (Regex) syntax and behavior vary heavily between programming languages (e.g., Python's re behaves differently than JavaScript's V8 engine or C#'s .NET engine).
URDT solves this fragmentation by acting as a True Universal Engine. It exposes a unified Node.js API and a Claude Code-compatible CLI that accepts a target string, a pattern, and a specific language flavor. It then executes the match natively using isolated engine runtimes, returning unified AST (Abstract Syntax Tree) data, match positions, performance metrics, and natural language explanations.

2. Core Architecture & Architecture Layout

URDT uses a provider-pattern bridge architecture. The Node.js core handles the input, spins up worker threads or WASM micro-runtimes for targeted language flavors, collects results, and standardizes the output payload.
       [ Claude Code / CLI Input ]
                   │
                   ▼
         [ Node.js Core Orchestrator ]
                   │
    ┌──────────────┼──────────────┬──────────────┐
    ▼              ▼              ▼              ▼
 [PCRE2/C++]    [V8/JS]       [Python]        [.NET]
 (Native bindings) (Built-in) (WASM/Worker) (WASM Edge)
    └──────────────┼──────────────┴──────────────┘
                   ▼
       [ Unified JSON Transformer ]
                   │
                   ▼
  [ Standard Output / Explainer Pipeline ]

3. Supported Architecture Engine Flavors

To be a "True Universal" tool, URDT must execute the expressions inside the actual compilation environments of the respective languages:

Flavor	Implementation in Node.js	Key Feature Tested
JavaScript (V8)	Native Node.js RegExp API	Lookbehinds, v-flag set notation
PCRE2 / PHP	Native C++ bindings (node-pcre2 wrapper)	Recursive patterns, backreferences
Python (re)	Python runtime via micro-worker or Pyodide WASM	Conditional matching, named groups
.NET (C#)	Compiled .NET logic via WASM or Edge.js wrapper	Right-to-left matching


4. Technical Specifications & Dependencies


4.1 System Dependencies

• Node.js: ^20.0.0 (Leveraging native ESM, modern node:worker_threads, and updated WASM support)
• Package Manager: npm or pnpm

4.2 Key Core Dependencies (package.json)

json
{
  "name": "@urdt/core",
  "version": "1.0.0",
  "type": "module",
  "main": "dist/index.js",
  "dependencies": {
    "commander": "^11.1.0",
    "picocolors": "^1.0.0",
    "re-tree-parser": "^1.0.0"
  },
  "devDependencies": {
    "typescript": "^5.0.0",
    "@types/node": "^20.0.0"
  }
}
Use code with caution.

5. Functional Implementation Requirements


5.1 The Unified Input Pattern

The orchestrator must accept a standard JSON request or CLI flags matching this interface:
typescript
interface URDTRequest {
  pattern: string;
  flags: string;
  targetText: string;
  flavor: 'javascript' | 'pcre2' | 'python' | '.NET';
}
Use code with caution.

5.2 The Unified Output Schema

Regardless of which micro-engine processes the match, the payload returned to Claude Code must be predictable:
typescript
interface URDTResponse {
  flavor: string;
  isValid: boolean;
  error?: {
    message: string;
    index: number; // Exactly where the pattern failed to compile
  };
  metrics: {
    executionTimeMs: number;
    stepsTaken?: number; // Catches catastrophic backtracking early
  };
  matches: Array<{
    value: string;
    index: number;
    groups: Record<string, string | undefined>;
  }>;
}
Use code with caution.

6. Claude Code Cloud Integration Strategy

To ensure URDT runs cleanly inside Claude Code's terminal environments without bloated external dependencies:
1. Self-Contained Executable Binaries: Ship flavor engines via highly optimized WebAssembly (WASM) modules embedded directly in the npm distribution package, removing the requirement for users to have Python or .NET globally installed on their machines.
2. Streaming Explanations: Provide a --verbose flag that outputs a structural breakdown tree of the regex pattern directly into the console output, allowing Claude to parse and debug developer patterns natively.
3. Catastrophic Backtracking Guard: Include a default execution timeout boundary (e.g., 200ms) enforced by Node.js worker_threads to prevent regular expressions from freezing the agent interface or infinite loop hangs.
Would you like to build out the TypeScript file structure scaffold, write the core Node.js engine orchestrator code, or focus on implementing a specific regex flavor module (like the Python or PCRE2 integration)?
