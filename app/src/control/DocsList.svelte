<script>
  // Where each project of the Space keeps its documentation (D86), to choose it and to open its files.
  import Combo from "@/lib/Combo.svelte";
  import { isFolderInside } from "@/lib/settings.js";
  import { t } from "@/lib/i18n.js";

  let {
    /** What `project_docs` tells. */
    projects = [],
    /** `(repo, { docs, docsFolder })`, without what is as usual. */
    onChoose = () => {},
    onOpenPath = () => {},
  } = $props();

  const nameOf = (path) => path.split("/").pop();
  const places = $derived([{ value: "", label: t("Automático") }, { value: "repo", label: t("En el repositorio") }, { value: "capy", label: t("En capy") }]);
  let invalid = $state(null);

  /** What was just chosen for each repository, until the list tells it. */
  let pending = {};
  $effect(() => {
    void projects;
    pending = {};
  });

  function save({ repo, chosen, ownFolder }, change) {
    const { docs, docsFolder } = (pending[repo] = { docs: chosen, docsFolder: ownFolder, ...pending[repo], ...change });
    onChoose(repo, { ...(docs ? { docs } : {}), ...(docsFolder ? { docsFolder } : {}) });
  }

  function setFolder(project, text) {
    const docsFolder = text.trim();
    invalid = docsFolder && !isFolderInside(docsFolder) ? project.root : null;
    if (!invalid) save(project, { docsFolder });
  }

  function whereOf({ place, folder, exists, problem }) {
    if (problem) return t("{folder} no es una carpeta dentro del repositorio: por ahora, en los temas", { folder });
    if (place === "capy") return t("En los temas de abajo");
    return exists ? t("En {folder}/, con el repositorio", { folder }) : t("En {folder}/, que se crea con el primer archivo", { folder });
  }
</script>

{#if projects.length}
  <h3>{t("Documentación")}</h3>
  <p class="about">{t("Cómo es el proyecto y por qué")}</p>
  {#each projects as project (project.root)}
    <details>
      <summary><b>{nameOf(project.root)}</b> <span class:problem={project.problem}>{whereOf(project)}</span></summary>
      <div class="choice">
        <Combo wide value={project.chosen ?? ""} options={places} onChange={(docs) => save(project, { docs })} />
        <input type="text" spellcheck="false" class:problem={invalid === project.root} aria-invalid={invalid === project.root} aria-label={t("Carpeta de la documentación")} title={t("Carpeta de la documentación")} placeholder={project.folder} value={project.ownFolder ?? ""} onchange={(e) => setFolder(project, e.currentTarget.value)} />
      </div>
      {#each project.files as file (file.path)}
        <button title={file.path} onclick={() => onOpenPath(`${project.root}/${file.path}`)}><span>{file.title || nameOf(file.path)}</span><small>{file.path}</small></button>
      {/each}
      {#if project.more}<p class="about">{t("y {n} más, en la misma carpeta", { n: project.more })}</p>{/if}
    </details>
  {/each}
{/if}

<style>
  h3 { margin: 12px 8px 0; color: var(--fg-muted); font-size: 0.9em; font-weight: 600; }
  .about { margin: 0 8px 4px; color: var(--fg-muted); font-size: 0.85em; }
  details { margin: 0 8px; }
  summary { padding: 4px 0; cursor: pointer; overflow-wrap: anywhere; }
  summary b { font-weight: 500; }
  summary span, small { color: var(--fg-muted); }
  summary .problem { color: var(--danger); }
  .choice { display: flex; flex-direction: column; gap: 4px; padding: 2px 0 6px; }
  input { box-sizing: border-box; width: 100%; padding: 5px 8px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-raised); color: var(--fg); font: inherit; }
  input.problem { border-color: var(--danger); }
  button { display: flex; flex-direction: column; box-sizing: border-box; width: 100%; padding: 4px 8px; border: 0; border-radius: 6px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  button:hover { background: var(--bg-hover); }
  button:focus-visible, input:focus-visible, summary:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  button span, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (pointer: coarse) {
    summary, button, input { min-height: 40px; }
    button { justify-content: center; }
  }
</style>
