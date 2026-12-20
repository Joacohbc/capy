<script>
  let { host, onDirtyChange = () => {} } = $props();
  globalThis.__capyFakeNoteEditor = { host, onDirtyChange };
  export function saveNow() {
    return globalThis.__capyFakeSaveNow ? globalThis.__capyFakeSaveNow() : Promise.resolve({ cancelled: false });
  }
  export function insertFiles(files) {
    return globalThis.__capyFakeInsertFiles ? globalThis.__capyFakeInsertFiles(files) : Promise.resolve();
  }
  export function isDirty() {
    return globalThis.__capyFakeIsDirty ? globalThis.__capyFakeIsDirty() : false;
  }
</script>

<div class="fake-note-editor"></div>
