// Compiled by `npm run typecheck` (never run): checks the declarations describe
// real usage, and that misuse is a type error.
import {
  FLAVORS, runEngine, runAllFlavors, validatePattern, translatePattern,
  explainPattern, renderExplanation, handleRequest, doctor, renderDoctor, buildEngines, startServer, codeSnippet,
  type Flavor, type URDTResponse, type Translation,
} from '@urdt/core';

async function usage(): Promise<void> {
  const first: Flavor = FLAVORS[0];
  const r: URDTResponse = await runEngine('python', { pattern: '(?P<y>\\d{4})', target: 'in 2024' });
  const year: string | null | undefined = r.matches[0]?.groups.y;
  const where: 'engine' | 'core' | 'none' | undefined = r.error?.indexSource;

  const all = await runAllFlavors({ pattern: '\\d+', source: first, target: 'a1', timeoutMs: 500 });
  for (const result of all.results) {
    if ('skipped' in result) console.log(result.reason);
    else console.log(result.translation.rewrites, result.metrics.executionTimeMs);
  }

  const check = await validatePattern('go', { pattern: '(?<=a)b' });
  console.log(check.warnings[0]?.span, check.coreAgrees);

  const t: Translation = translatePattern('a++', 'pcre2', '.NET');
  if (t.ok) console.log(t.pattern, t.flags);
  else console.log(t.error);

  const e = explainPattern('a+', 'go');
  console.log(renderExplanation(e), e.ok ? e.parts[0]?.description : e.error.index);

  await handleRequest({ pattern: 'a', targetText: 'a', flavor: 'all', mode: 'match' });
  console.log(renderDoctor(await doctor()), buildEngines({ only: ['go'] })[0]?.status, year, where);
  const { url, server } = await startServer({ port: 0 });
  server.close();
  console.log(url.toUpperCase(), codeSnippet('python', '\\d+', 'i')?.code.length);

  // @ts-expect-error: not a flavor
  await runEngine('cobol', { pattern: 'a', target: 'a' });
  // @ts-expect-error: target is required for matching
  await runEngine('go', { pattern: 'a' });
}
void usage;
