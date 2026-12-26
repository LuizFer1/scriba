export const meta = {
  name: 'scriba-versao',
  description: 'Implementa uma versão do plano do Scriba: Sonnet (low) codifica, Opus (high) revisa, com portões de qualidade',
  whenToUse: 'Para desenvolver uma versão do plano do Scriba. args: { version, plan?, tasks?, skip?, hard?, planOnly? }; ex.: { version: "0.2.2", plan: "docs/plano-plugins.md", tasks: "docs/plano-0.2.2.md" }',
  phases: [
    { title: 'Planejar', detail: 'Opus high quebra a versão em tarefas sequenciais', model: 'opus' },
    { title: 'Codificar e revisar', detail: 'por tarefa: Sonnet low codifica e commita, Opus high revisa, até 3 rodadas' },
    { title: 'Portões', detail: 'fmt, clippy, testes, limite de 800 linhas, um cargo por vez', model: 'sonnet' },
    { title: 'Revisão final', detail: 'Opus high revisa o diff da versão inteira contra o plano e os portões', model: 'opus' },
  ],
}

// Um agente por vez mexe na árvore e roda cargo: a máquina do usuário reinicia sob builds paralelos.
// Por isso tudo aqui é sequencial e nada usa worktree.

const version = args && args.version
if (!version) throw new Error('Passe args: { version: "0.1.3" }')
const planFile = args.plan || 'docs/plano-v0.2.md'
// Um plano que já traz as tarefas: Planejar só as transcreve.
const tasksFile = args.tasks
// Só o plano antigo tem o catálogo de recursos do Obsidian ao lado.
const catalog = planFile === 'docs/plano-v0.2.md'
const context = `${planFile}, seção "${sectionOf(version)}"${tasksFile ? `, e as tarefas em ${tasksFile} (as regras da versão estão no começo do arquivo)` : ''}`
// A 0.2.0 é a seção "## 8" do plano (com as subseções 8.1 a 8.10); as 0.1.x são "### <versão>".
function sectionOf(version) {
  return version === '0.2.0'
    ? '## 8 (Versão 0.2.0, subseções 8.1 a 8.10; o que §8.9 reserva ao usuário fica fora, anotado como pendente)'
    : `### ${version}`
}

const CODER = { model: 'sonnet', effort: 'low' }
// Tarefas que mexem em muitos arquivos de uma vez pedem mais esforço de quem codifica.
const coderFor = id => ((args.hard || []).map(String).includes(String(id)) ? { ...CODER, effort: 'high' } : CODER)
const REVIEWER = { model: 'opus', effort: 'high' }
const MAX_ROUNDS = 3

const BUILD_RULES = `Regras de build (obrigatórias, a máquina reinicia sob carga):
- Todo comando cargo com 2 jobs e prioridade baixa, no Bash: \`nice -n 10 env CARGO_BUILD_JOBS=2 cargo test -p scriba-core\`. Onde um texto disser só \`CARGO_BUILD_JOBS=2 cargo\`, use essa forma.
- Sempre a pasta \`target/\` padrão; não use CARGO_TARGET_DIR nem \`cargo clean\`.
- Um cargo por vez; nunca rode dois ao mesmo tempo. Outra sessão do usuário também compila nesta máquina: antes de cada comando cargo, espere os outros terminarem com \`for i in $(seq 110); do tasklist | grep -qi cargo.exe || break; sleep 5; done\` (com timeout de 600000; se ainda houver um no fim, repita). Nunca encerre um processo que não é seu. Um comando que passe de 10 minutos roda com run_in_background, e você espera ele terminar antes de qualquer outra coisa que mexa em arquivo ou use cargo.
- Durante o trabalho prefira \`cargo test -p scriba-core\` ou \`-p scriba-features\` e testes filtrados; o workspace inteiro roda só no portão.
- Nada de build de release nem empacotamento.
- Se encontrar um arquivo-fonte zerado ou com bytes NUL, pare e relate.`

const RULES = `Regras de código do projeto (docs/plano-v0.2.md §5.1): R1 menos código (reaproveitar antes de escrever, apagar código morto, abstração só no segundo uso); R2 legível (funções curtas, nomes claros); R3 limite de 800 linhas por .rs, alerta aos 600; R4 um módulo por recurso, lógica sem GPUI em scriba-core ou scriba-features, interface em scriba-shell, no crate do plugin ou em scriba-app; R5 sem unwrap/expect/panic/índice que estoure fora de testes; R6 dependência nova só com justificativa e licença compatível com Apache-2.0.`

const TASKS = {
  type: 'object',
  properties: {
    summary: { type: 'string' },
    tasks: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          id: { type: 'string' },
          title: { type: 'string' },
          goal: { type: 'string' },
          files: { type: 'array', items: { type: 'string' } },
          tests: { type: 'string' },
          done: { type: 'string', description: 'critério de pronto verificável' },
          behaviorChange: { type: 'boolean', description: 'false para refatoração pura' },
        },
        required: ['id', 'title', 'goal', 'files', 'tests', 'done', 'behaviorChange'],
      },
    },
  },
  required: ['summary', 'tasks'],
}

const WORK = {
  type: 'object',
  properties: {
    status: { type: 'string', enum: ['done', 'blocked'] },
    commit: { type: 'string', description: 'hash do commit local, vazio se bloqueado' },
    changes: { type: 'string' },
    testsRun: { type: 'string', description: 'comandos rodados e resultado' },
    notes: { type: 'string' },
  },
  required: ['status', 'commit', 'changes', 'testsRun', 'notes'],
}

const REVIEW = {
  type: 'object',
  properties: {
    approved: { type: 'boolean' },
    findings: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          severity: { type: 'string', enum: ['blocker', 'major', 'minor'] },
          file: { type: 'string' },
          line: { type: 'integer' },
          problem: { type: 'string' },
          fix: { type: 'string' },
        },
        required: ['severity', 'file', 'problem', 'fix'],
      },
    },
    summary: { type: 'string' },
  },
  required: ['approved', 'findings', 'summary'],
}

const GATE = {
  type: 'object',
  properties: {
    passed: { type: 'boolean' },
    checks: {
      type: 'array',
      items: {
        type: 'object',
        properties: { name: { type: 'string' }, ok: { type: 'boolean' }, detail: { type: 'string' } },
        required: ['name', 'ok', 'detail'],
      },
    },
  },
  required: ['passed', 'checks'],
}

const blocking = r => r.findings.filter(f => f.severity !== 'minor')
const fmtFindings = fs => fs.map((f, i) => `${i + 1}. [${f.severity}] ${f.file}${f.line ? ':' + f.line : ''}: ${f.problem}\n   Correção: ${f.fix}`).join('\n')

// 1. Planejar
phase('Planejar')
const base = await agent(
  `Rode \`git rev-parse HEAD\` no repositório D:\\Projetos Pessoais\\Textus e responda só o hash.`,
  { label: 'base', phase: 'Planejar', ...CODER },
)
const baseRev = String(base).trim().split(/\s+/).pop()

const transcribe = `Repositório D:\\Projetos Pessoais\\Textus. Transcreva as tarefas de ${tasksFile} para o formato pedido, na mesma ordem, uma entrada por "### Tarefa N", com id "N".
Pule as tarefas ${(args.skip || []).join(', ') || '(nenhuma)'}. Não junte, não divida, não invente e não edite nada.
Em goal, escreva "Siga a Tarefa N de ${tasksFile}" e o resumo dela; o implementador lê o arquivo.
behaviorChange é false em todas, salvo se a tarefa disser o contrário.`
const plan = await agent(
  tasksFile ? transcribe : `Você vai preparar a implementação da versão ${version} do Scriba (repositório D:\\Projetos Pessoais\\Textus, branch atual).
Leia a seção "${sectionOf(version)}" de ${planFile} e ${catalog ? 'as seções §4 (convenções), §5 (portões de qualidade) e §6 (decisões do usuário), e os itens dessa versão em docs/obsidian-recomendacoes.md' : 'o resto do plano, com as decisões e os portões'}. Leia o código que a versão toca.
Quebre a versão em tarefas pequenas e SEQUENCIAIS (cada uma vira um commit; a ordem importa). Regras:
- Divisão de arquivo ou refatoração sem mudança de comportamento é tarefa própria, antes do recurso (R3).
- Cada tarefa cabe num commit revisável (de preferência < 400 linhas de diff).
- Liste arquivos, testes a escrever ou rodar e um critério de pronto verificável.
- A última tarefa é sempre: atualizar Spec/README conforme §9 do plano para esta versão e subir a versão em [workspace.package] do Cargo.toml para ${version}, com Cargo.lock em dia.
${RULES}
Não edite nada, só leia.`,
  { label: `plano ${version}`, phase: 'Planejar', schema: TASKS, ...(tasksFile ? CODER : REVIEWER) },
)
log(`${plan.tasks.length} tarefas: ${plan.tasks.map(t => t.id).join(', ')}`)
if (args.planOnly) return { version, baseRev, plan }

// 2. Codificar e revisar, uma tarefa por vez
phase('Codificar e revisar')
const done = []
for (const t of plan.tasks) {
  const brief = `Tarefa ${t.id} da versão ${version}: ${t.title}
Objetivo: ${t.goal}
Arquivos: ${t.files.join(', ')}
Testes: ${t.tests}
Pronto quando: ${t.done}
Mudança de comportamento: ${t.behaviorChange ? 'sim' : 'não (refatoração pura: o comportamento e os testes existentes não mudam)'}`

  let work = await agent(
    `Implemente esta tarefa no repositório D:\\Projetos Pessoais\\Textus (branch atual). Contexto: ${context}. Portões: docs/plano-v0.2.md §5.
${brief}
${RULES}
${BUILD_RULES}
Ao terminar: rode \`cargo fmt\` e os testes relevantes; depois faça UM commit local (sem push) com mensagem em inglês no estilo do histórico (\`git log -5 --oneline\`), terminando com a linha
Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>
Se algo impedir a tarefa, não force: devolva status "blocked" com o motivo.`,
    { label: `codar ${t.id}`, phase: 'Codificar e revisar', schema: WORK, ...coderFor(t.id) },
  )

  let review = null
  for (let round = 1; work && work.status === 'done' && round <= MAX_ROUNDS; round++) {
    review = await agent(
      `Revise o último commit (${work.commit}) do repositório D:\\Projetos Pessoais\\Textus: \`git show ${work.commit}\`. Leia o código ao redor quando precisar.
${brief}
Relato do implementador: ${work.changes}
Testes rodados: ${work.testsRun}
Contexto: ${context}.
Verifique: corretude (bugs, casos de borda, regressões), se cumpre o critério de pronto, se uma refatoração pura mudou comportamento, testes suficientes (G3), e as regras ${RULES}
Também: strings novas nos dois locales (pt-BR e en), comandos novos no registro de comandos, cores só do tema (V4 a V6), quando houver interface.
Não edite nem compile; só leia. Aprove só se não houver achado blocker ou major.`,
      { label: `revisar ${t.id} #${round}`, phase: 'Codificar e revisar', schema: REVIEW, ...REVIEWER },
    )
    if (!review || review.approved || !blocking(review).length) break
    if (round === MAX_ROUNDS) break
    work = await agent(
      `O revisor pediu correções no commit ${work.commit} (tarefa ${t.id} da versão ${version}) no repositório D:\\Projetos Pessoais\\Textus.
${brief}
Achados:
${fmtFindings(review.findings)}
Corrija os blocker e major; os minor só se forem baratos. ${BUILD_RULES}
Rode os testes relevantes e faça um NOVO commit local (sem push, sem amend) com a mesma linha final Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>. Devolva o hash do novo commit.`,
      { label: `corrigir ${t.id} #${round}`, phase: 'Codificar e revisar', schema: WORK, ...coderFor(t.id) },
    )
  }
  const ok = work && work.status === 'done' && review && (review.approved || !blocking(review).length)
  done.push({ task: t.id, title: t.title, ok, work, review })
  if (!ok && !((args && args.accept) || []).includes(t.id)) {
    log(`Tarefa ${t.id} não passou: parando a versão para decisão humana.`)
    return { version, baseRev, stopped: t.id, plan, done }
  }
  log(`Tarefa ${t.id} aprovada`)
}

// 3. Portões automáticos (um cargo por vez)
phase('Portões')
const gatePrompt = `No repositório D:\\Projetos Pessoais\\Textus, rode UM de cada vez, na ordem, e relate cada um:
1. \`cargo fmt --check\`
2. \`CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings\`
3. \`CARGO_BUILD_JOBS=2 cargo test --workspace\`
4. Limite de linhas (G6): \`git ls-files '*.rs' | xargs wc -l | awk '$1 > 800 && $2 != "total"'\` deve vir vazio.
5. G4: \`git diff ${baseRev}.. -- '*.rs'\` sem \`unwrap(\`, \`expect(\`, \`panic!\` ou \`unreachable!\` acrescentados fora de testes.
6. G5: \`git diff ${baseRev}.. -- Cargo.toml '**/Cargo.toml'\` sem dependência nova não justificada no commit.
${BUILD_RULES}
Não corrija nada; só relate. passed = todos ok.`
let gate = await agent(gatePrompt, { label: 'portões', phase: 'Portões', schema: GATE, ...CODER })
for (let round = 1; gate && !gate.passed && round <= MAX_ROUNDS; round++) {
  const failed = gate.checks.filter(c => !c.ok)
  await agent(
    `Os portões da versão ${version} falharam no repositório D:\\Projetos Pessoais\\Textus:
${failed.map(c => `- ${c.name}: ${c.detail}`).join('\n')}
Corrija na menor mudança possível. ${RULES}
${BUILD_RULES}
Faça um commit local (sem push) com a linha final Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>.`,
    { label: `corrigir portões #${round}`, phase: 'Portões', schema: WORK, ...CODER },
  )
  gate = await agent(gatePrompt, { label: `portões #${round + 1}`, phase: 'Portões', schema: GATE, ...CODER })
}
if (!gate || !gate.passed) {
  log('Portões não passaram depois das correções: parando para decisão humana.')
  return { version, baseRev, stopped: 'portões', plan, done, gate }
}

// 4. Revisão final da versão inteira
phase('Revisão final')
const finalPrompt = `Revisão final da versão ${version} do Scriba no repositório D:\\Projetos Pessoais\\Textus: \`git log ${baseRev}..\` e \`git diff ${baseRev}..\`.
Compare com ${context} (itens, critérios de pronto, decisões)${catalog ? ' e com os itens em docs/obsidian-recomendacoes.md ("Como vai funcionar")' : ''}.${tasksFile && args.skip ? ` As tarefas ${args.skip.join(', ')} ficam fora desta execução.` : ''}
Verifique: tudo da versão foi entregue; nada fora de escopo; corretude entre as tarefas (integração, regressões); ${RULES}
Design (§5.3, quando houver interface): comportamento igual ao "Como vai funcionar" e ao protótipo do item; strings nos dois locales; comandos no registro (paleta e atalhos); cores do tema; estados vazio, erro e indexando.
Não edite nem compile. Aprove só sem blocker ou major.`
let final = await agent(finalPrompt, { label: 'revisão final', phase: 'Revisão final', schema: REVIEW, ...REVIEWER })
for (let round = 1; final && !final.approved && blocking(final).length && round < MAX_ROUNDS; round++) {
  await agent(
    `A revisão final da versão ${version} pediu correções no repositório D:\\Projetos Pessoais\\Textus:
${fmtFindings(blocking(final))}
Corrija. ${RULES}
${BUILD_RULES}
Depois rode \`cargo fmt --check\`, \`CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings\` e \`CARGO_BUILD_JOBS=2 cargo test --workspace\`, um de cada vez, e faça um commit local (sem push) com a linha final Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>.`,
    { label: `corrigir final #${round}`, phase: 'Revisão final', schema: WORK, ...CODER },
  )
  final = await agent(finalPrompt, { label: `revisão final #${round + 1}`, phase: 'Revisão final', schema: REVIEW, ...REVIEWER })
}

const approved = !!final && (final.approved || !blocking(final).length)
log(approved ? `Versão ${version} pronta para push, CI e release.` : `Versão ${version} com achados em aberto.`)
return { version, baseRev, approved, plan: plan.summary, tasks: done.map(d => ({ task: d.task, title: d.title, commit: d.work && d.work.commit })), gate: gate.checks, final }
