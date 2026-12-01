// Listening TCP ports; HTTP ones open in the browser.
const INTERVAL_MS = 5000;

export function mount(_section, el, capy) {
  const { chip, chips, icon, empty, render: put } = capy.kit;
  let onlyHttp = capy.storage.get("onlyHttp", true);
  let ports = null;

  function actions() {
    capy.section.setActions([
      { label: "HTTP", title: "Solo puertos que responden HTTP", active: onlyHttp, run: () => toggle(true) },
      { label: "Todos", title: "Todos los puertos en escucha", active: !onlyHttp, run: () => toggle(false) },
    ]);
  }

  function toggle(value) {
    onlyHttp = value;
    capy.storage.set("onlyHttp", value);
    actions();
    render();
  }

  function render() {
    if (!ports) return put(el, empty("Buscando puertos…"));
    const shown = ports.filter((p) => !onlyHttp || p.http);
    capy.section.setBadge(`(${shown.length})`);
    if (!shown.length) return put(el, empty(onlyHttp ? "Ningún servidor HTTP local." : "Ningún puerto en escucha."));
    put(el,
      chips(
        ...shown.map((p) =>
          chip({
            text: `:${p.port}`,
            icon: p.http ? icon("http", 12) : null,
            tone: p.http ? null : "dim",
            title: `${p.name || "proceso desconocido"}${p.pid ? ` (pid ${p.pid})` : ""}${p.http ? "\nClic: abrir http://localhost:" + p.port : ""}`,
            onClick: p.http ? () => capy.openUrl(`http://localhost:${p.port}`) : null,
          }),
        ),
      ),
    );
  }

  actions();
  render();
  return capy.every(INTERVAL_MS, async () => {
    ports = await capy.system.ports();
    render();
  });
}
