// Type declarations for @urdt/core. The implementation is plain JavaScript in src/.

export type Flavor = 'javascript' | 'pcre2' | 'perl' | 'python' | '.NET' | 'java' | 'ruby' | 'go' | 'rust' | 'posix' | 'cpp' | 'icu' | 'emacs';
export type FlavorOrAll = Flavor | 'all';

/** All nine flavors, in URDT's order. */
export declare const FLAVORS: readonly Flavor[];
/** Runtime flags (i, m, s, x) each flavor accepts. */
export declare const FLAG_SUPPORT: Readonly<Record<Flavor, ReadonlySet<string>>>;
/** Default match time budget: 200 ms. */
export declare const MATCH_TIMEOUT_MS: number;

// ---- matching -------------------------------------------------------------

export interface URDTError {
  message: string;
  /** UTF-16 offset in the pattern; 0 when indexSource is "none". */
  index: number;
  /** Who supplied the position: the engine, URDT's parser, or nobody. */
  indexSource: 'engine' | 'core' | 'none';
}

export interface URDTMatch {
  value: string;
  /** UTF-16 offset in the target text. */
  index: number;
  /** Named groups; null when a group did not take part in the match. */
  groups: Record<string, string | null>;
}

/** The spec's URDTResponse, plus truncated and timedOut. */
export interface URDTResponse {
  flavor: string;
  isValid: boolean;
  error: URDTError | null;
  metrics: { executionTimeMs: number; stepsTaken?: number };
  matches: URDTMatch[];
  /** Stopped at the 10,000-match cap. */
  truncated: boolean;
  /** Stopped at the time budget. */
  timedOut: boolean;
}

export interface MatchOptions {
  pattern: string;
  flags?: string;
  target: string;
  /** Match time budget in milliseconds (default 200). */
  timeoutMs?: number;
  /** posix only: names for its numbered groups, as `translatePattern` gives them. */
  groupNames?: (string | null)[];
}

export interface TranslationNotes {
  rewrites: string[];
  warnings: string[];
}

export interface TranslatedResponse extends URDTResponse {
  /** The pattern as translated for this flavor. */
  pattern: string;
  /** The runtime flags it ran with. */
  flags: string;
  translation: TranslationNotes;
}

/** A flavor the translator could not express the pattern in. */
export interface SkippedFlavor {
  flavor: Flavor;
  skipped: true;
  reason: string;
  /** The engine is not set up on this machine (see `urdt doctor`), rather than the pattern being untranslatable. */
  unavailable?: true;
}

export interface Consensus {
  ranFlavors: Flavor[];
  skippedFlavors: Flavor[];
  /** The subset of skippedFlavors whose engine is not set up here. */
  unavailableFlavors: Flavor[];
  agreeOnValidity: boolean;
  agreeOnMatches: boolean;
}

export interface AllFlavorsResult {
  source: Flavor;
  pattern: string;
  results: Array<TranslatedResponse | SkippedFlavor>;
  consensus: Consensus;
}

/** Run `pattern`, written in `flavor`'s own syntax, on that flavor's engine. */
export declare function runEngine(flavor: Flavor, options: MatchOptions): Promise<URDTResponse>;

/** Translate `pattern` from `source` into every flavor and run them all. */
export declare function runAllFlavors(options: MatchOptions & { source: Flavor }): Promise<AllFlavorsResult>;

/** Stop every helper process. They also stop when Node exits. */
export declare function stopHelpers(): void;

// ---- validation -------------------------------------------------------------

export interface AstNode {
  type: string;
  value?: unknown;
  /** UTF-16 offsets [start, end). */
  span: [number, number];
}

export interface FeatureWarning {
  feature: string;
  support: 'rejected' | 'different_meaning';
  message: string;
  span: [number, number];
}

export interface ValidationResult {
  flavor: Flavor;
  /** The flavor's own engine decides. */
  isValid: boolean;
  error: URDTError | null;
  ast: AstNode | null;
  features: string[];
  warnings: FeatureWarning[];
  /** Whether URDT's static check reached the same verdict as the engine. */
  coreAgrees: boolean;
  metrics: { executionTimeMs: number };
}

export interface AllFlavorsValidation {
  source: Flavor;
  pattern: string;
  results: Array<(ValidationResult & { pattern: string; flags: string; translation: TranslationNotes }) | SkippedFlavor>;
  validIn: Flavor[];
  invalidIn: Flavor[];
  notExpressibleIn: Flavor[];
  unavailableIn: Flavor[];
}

export declare function validatePattern(flavor: Flavor, options: { pattern: string; flags?: string }): Promise<ValidationResult>;
export declare function validateAllFlavors(options: { pattern: string; source: Flavor; flags?: string }): Promise<AllFlavorsValidation>;

// ---- translation ------------------------------------------------------------

export type Translation =
  | {
      ok: true; pattern: string; flags: string; rewrites: string[]; warnings: string[];
      /** For posix (no named groups): the source name of each numbered group; empty otherwise. */
      groupNames: (string | null)[];
    }
  | { ok: false; error: string };

/** Translate `pattern` from one flavor to another, keeping its meaning under `flags`. */
export declare function translatePattern(pattern: string, from: Flavor, to: Flavor, flags?: string): Translation;

// ---- explanations -------------------------------------------------------------

export interface ExplainedPart {
  text: string;
  span: [number, number];
  description: string;
  notes?: string[];
  children?: ExplainedPart[];
}

export type Explanation =
  | { ok: true; pattern: string; flavor: Flavor; flags: string; parts: ExplainedPart[] }
  | { ok: false; error: { message: string; index: number } };

export declare function explainPattern(pattern: string, flavor?: Flavor, flags?: string): Explanation;
export declare function renderExplanation(explanation: Explanation): string;

// ---- JSON requests -------------------------------------------------------------

/** The spec's URDTRequest, plus URDT's extras. Everything but `pattern` is optional. */
export interface URDTRequest {
  pattern: string;
  flags?: string;
  targetText?: string;
  /** Alias for targetText. */
  target?: string;
  flavor?: FlavorOrAll;
  source?: Flavor;
  mode?: 'match' | 'validate' | 'explain';
  timeoutMs?: number;
}

export type RequestResult =
  | URDTResponse
  | AllFlavorsResult
  | ValidationResult
  | AllFlavorsValidation
  | (Explanation & { text: string });

/** Run one request. Never throws: a malformed request returns an invalid result. */
export declare function handleRequest(request: URDTRequest | unknown): Promise<RequestResult>;
/** A single request gives a single result; an array gives an array, in order. */
export declare function handleRequests(input: URDTRequest | URDTRequest[] | unknown): Promise<RequestResult | RequestResult[]>;
export declare function normalizeRequest(raw: unknown):
  | { request: Required<Omit<URDTRequest, 'targetText' | 'target'>> & { target: string | undefined } }
  | { problem: string };

// ---- examples ----------------------------------------------------------

export type ExampleUse = 'validate' | 'extract' | 'find' | 'split';

export interface Example {
  id: string;
  title: string;
  category: string;
  use: ExampleUse;
  /** The flavor the pattern is written in. */
  flavor: Flavor;
  pattern: string;
  flags: string;
  text: string;
  /** The values matched on its own flavor. */
  matches: string[];
  /** What the pattern does not cover. */
  note: string;
  /** Flavors that do not give the same matches. */
  differs: Flavor[];
  /** Flavors the pattern cannot be translated into. */
  unsupported: Flavor[];
}

export declare const EXAMPLE_CATEGORIES: readonly { id: string; title: string }[];
export declare const USES: readonly ExampleUse[];
export declare function listExamples(filter?: { category?: string; use?: ExampleUse; search?: string }): Example[];
export declare function getExample(id: string): Example | null;

// ---- setup -------------------------------------------------------------

export interface DoctorEntry {
  flavor: Flavor;
  status: 'ready' | 'not built' | 'missing' | 'error';
  version: string | null;
  detail: string;
  /** What to do about it, when not ready. */
  fix: string | null;
}

/** Check every flavor by running a real match on its engine. */
export declare function doctor(): Promise<DoctorEntry[]>;
export declare function renderDoctor(entries: DoctorEntry[]): string;

export interface BuildResult {
  flavor: Flavor;
  status: 'built' | 'skipped' | 'failed';
  detail: string;
}

/** Build the PCRE2, .NET, Java and Go helpers with the toolchains available. */
export declare function buildEngines(options?: { only?: Flavor[]; log?: (line: string) => void }): BuildResult[];

/** The playground: a local web page that runs a pattern on every flavor (`urdt serve`). */
export interface PlaygroundServer {
  /** The node:http server; close() stops it. */
  server: { close(callback?: (err?: Error) => void): unknown; address(): unknown };
  /** e.g. http://127.0.0.1:4870/ */
  url: string;
}
/** Start the playground. `port: 0` picks a free port. Listens on 127.0.0.1 unless `host` says otherwise. */
export declare function startServer(options?: { port?: number; host?: string }): Promise<PlaygroundServer>;

/** "Copy as code": a snippet that finds every match in a variable named `text`, in `flavor`'s language. */
export declare function codeSnippet(flavor: Flavor, pattern: string, flags?: string): { language: string; code: string } | null;
