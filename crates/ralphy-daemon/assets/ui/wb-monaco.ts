/* ---------------------------------------------------------------------------
   ralphy workbench shell — the Monaco boot seam (#308)

   Monaco is the workbench's ONE editor engine. It boots through its own AMD
   loader, so creating an editor is asynchronous: every caller goes through
   `WBMonaco.ready()` (one memoised boot for the whole page) and only then
   `WBMonaco.create()`.

   Load order is load-bearing: `vendor/monaco/vs/loader.js` installs a global
   `define` with `define.amd`, which every UMD vendor on the page (marked,
   DOMPurify, mermaid, Wunderbaum, xterm + addons) would latch onto instead of
   exporting its global. The loader tag therefore comes AFTER all of them.
--------------------------------------------------------------------------- */
import { amdQuiet } from "./wb-vendor-load.ts";
import { registerGrammars } from "./wb-monaco-grammars.ts";
import type { LanguageConfig, MonarchGrammar } from "./wb-monaco-grammars.ts";

/** A Monaco model URI (`monaco.Uri.file`). */
type MonacoUri = { readonly path: string };

/** A span of a model's text. */
export type MonacoRange = {
  startLineNumber: number;
  startColumn: number;
  endLineNumber: number;
  endColumn: number;
};

/** A Monaco text model. */
export interface MonacoModel {
  findNextMatch(
    searchString: string,
    searchStart: { lineNumber: number; column: number },
    isRegex: boolean,
    matchCase: boolean,
    wordSeparators: string | null,
    captureMatches: boolean,
  ): { range: MonacoRange } | null;
  getLineCount(): number;
  getLinesContent(): string[];
  getValue(): string;
  getValueLength(): number;
  getValueInRange(range: MonacoRange): string;
  getEOL(): string;
  getOptions(): { tabSize: number };
  dispose(): void;
}

/** What a Monaco `on…`/`add…` call returns. */
export interface MonacoDisposable {
  dispose(): void;
}

/** The options the workbench gives a code editor (`editorOptions`). */
export type EditorOptions = {
  lineNumbersMinChars?: number;
  folding?: boolean;
  lineDecorationsWidth?: number;
  glyphMargin?: boolean;
  theme?: string;
  automaticLayout?: boolean;
  readOnly?: boolean;
  minimap?: { enabled: boolean };
  wordBasedSuggestions?: string;
  quickSuggestions?: boolean;
  wordWrap?: string;
  wordWrapColumn?: number;
  fontFamily?: string;
  fontSize?: number;
  lineNumbers?: string;
  renderLineHighlight?: string;
  matchBrackets?: string;
  scrollBeyondLastLine?: boolean;
  model?: MonacoModel;
};

/** The options of the diff pane (`createDiff`). */
type DiffEditorOptions = EditorOptions & {
  originalEditable?: boolean;
  renderSideBySide?: boolean;
  useInlineViewWhenSpaceIsLimited?: boolean;
  renderMarginRevert?: boolean;
  hideUnchangedRegions?: { enabled: boolean };
};

/** A Monaco code editor. */
export interface MonacoEditor {
  getModel(): MonacoModel | null;
  getValue(): string;
  setValue(value: string): void;
  updateOptions(options: EditorOptions): void;
  layout(): void;
  focus(): void;
  dispose(): void;
  onDidChangeModelContent(listener: () => void): MonacoDisposable;
  onDidChangeCursorSelection(listener: () => void): MonacoDisposable;
  getPosition(): { lineNumber: number; column: number } | null;
  getSelection(): (MonacoRange & { isEmpty(): boolean }) | null;
  addAction(action: {
    id: string;
    label: string;
    keybindings: number[];
    run: () => void;
  }): MonacoDisposable;
  setSelection(range: MonacoRange): void;
  revealRangeInCenter(range: MonacoRange): void;
  trigger(
    source: string,
    handlerId: string,
    payload: { searchString: string; isRegex: boolean; matchCase: boolean },
  ): void;
  getAction(id: string): { run(): Promise<void> } | null;
}

/** A Monaco diff editor: the HEAD side and the working side. */
export interface MonacoDiffEditor {
  setModel(model: { original: MonacoModel; modified: MonacoModel }): void;
  getModel(): { original: MonacoModel; modified: MonacoModel } | null;
  getModifiedEditor(): MonacoEditor;
  updateOptions(options: EditorOptions): void;
  layout(): void;
  dispose(): void;
}

/** The provider switches of a language's defaults. */
type ModeConfiguration = { [provider: string]: boolean };

/** A language's defaults: which providers it runs. */
interface LanguageDefaults {
  setModeConfiguration(configuration: ModeConfiguration): void;
}

/** The vendored Monaco (`vendor/monaco`): the global `monaco` once it booted. */
export interface Monaco {
  editor: {
    defineTheme(
      name: string,
      theme: {
        base: string;
        inherit: boolean;
        colors: { [color: string]: string };
        rules: { token: string; foreground: string; fontStyle?: string }[];
      },
    ): void;
    create(container: HTMLElement, options: EditorOptions): MonacoEditor;
    createDiffEditor(container: HTMLElement, options: DiffEditorOptions): MonacoDiffEditor;
    createModel(value: string, language: string | undefined, uri: MonacoUri): MonacoModel;
  };
  Uri: { file(path: string): MonacoUri };
  KeyMod: { CtrlCmd: number };
  KeyCode: { KeyS: number };
  languages: {
    register(language: { id: string; extensions: string[] }): void;
    setMonarchTokensProvider(languageId: string, grammar: MonarchGrammar): MonacoDisposable;
    setLanguageConfiguration(languageId: string, configuration: LanguageConfig): MonacoDisposable;
    json?: {
      jsonDefaults?: LanguageDefaults & {
        setDiagnosticsOptions(options: { validate: boolean; schemaValidation: string }): void;
      };
    };
    css?: { cssDefaults?: LanguageDefaults & { setOptions(options: { validate: boolean }): void } };
    html?: { htmlDefaults?: LanguageDefaults };
    typescript?: {
      typescriptDefaults?: TypescriptDefaults;
      javascriptDefaults?: TypescriptDefaults;
    };
  };
}

/** The TypeScript and JavaScript defaults. */
interface TypescriptDefaults extends LanguageDefaults {
  setDiagnosticsOptions(options: {
    noSemanticValidation: boolean;
    noSyntaxValidation: boolean;
    noSuggestionDiagnostics: boolean;
  }): void;
}

/** What `create` builds a code editor from. */
type CreateSpec = {
  value: string;
  path: string;
  uid: number;
  project: string;
  wordWrap?: string | undefined;
  narrow: boolean;
  /** A pane that shows text and never saves it. */
  readOnly?: boolean;
};

export const WBMonaco = (function () {
  // ADR-0035's warm-dark palette, as literal hex — Monaco's theme API takes no
  // CSS variables, so these mirror :root in styles.css. Keep them in lockstep
  // with the stylesheet: a drift here shows up as chrome that is a different
  // shade from the pane it sits in.
  //
  // `editorBg` is the ONE deliberate exception: the code surface itself is
  // always pure black, not `--log-bg`. Everything around it (widgets, inputs,
  // the pane) stays warm-dark, so the text field reads as its own plane.
  const TOKENS = {
    editorBg: "#000000",
    logBg: "#2a2521",
    surface: "#342d27",
    surfaceHi: "#423a31",
    border: "#4c4239",
    text: "#d4ccc0",
    textMuted: "#a49c91",
    consoleText: "#e8d9a8",
  };

  function defineTheme(monaco: Monaco) {
    monaco.editor.defineTheme("wb", {
      base: "vs-dark",
      inherit: true,
      colors: {
        "editor.background": TOKENS.editorBg,
        "editor.foreground": TOKENS.text,
        "editorGutter.background": TOKENS.editorBg,
        "minimap.background": TOKENS.editorBg,
        "editorLineNumber.foreground": TOKENS.textMuted,
        "editorCursor.foreground": TOKENS.text,
        "editor.selectionBackground": TOKENS.surfaceHi,
        // On black the warm surface tone is too loud for a "current line" hint,
        // so the highlight is a near-black lift rather than `--surface`.
        "editor.lineHighlightBackground": "#141210",
        "editorWidget.background": TOKENS.surface,
        "editorWidget.border": TOKENS.border,
        "input.background": TOKENS.logBg,
        "input.foreground": TOKENS.text,
        "input.border": TOKENS.border,
        "editor.findMatchBackground": "#4a3f22",
        "editor.findMatchHighlightBackground": "#3a3016",
        "editorBracketMatch.background": "#2b2410",
        "editorBracketMatch.border": "#5a4a1e",
      },
      rules: [
        { token: "comment", foreground: "a49c91", fontStyle: "italic" },
        { token: "keyword", foreground: "c98a7d" },
        { token: "type", foreground: "cba6c3" },
        { token: "type.identifier", foreground: "cba6c3" },
        { token: "number", foreground: "d8a76a" },
        { token: "string", foreground: "9fb98a" },
        { token: "variable", foreground: "9db7c9" },
        { token: "attribute.name", foreground: "e8d9a8" },
        { token: "attribute.value", foreground: "9fb98a" },
        { token: "tag", foreground: "c98a7d" },
        { token: "delimiter", foreground: "a49c91" },
        { token: "operator", foreground: "a49c91" },
        { token: "metatag", foreground: "a49c91" },
      ],
    });
  }

  // The four LSP contributions ship with `editor.main`, but their heavy workers
  // are deliberately NOT vendored — leaving a provider on means a lazily-loaded
  // mode chunk asking for a worker that 404s. Language *services* are out of
  // scope (PRD #297); Monarch highlighting needs none of this.
  // NOTE `tokens` is deliberately absent. It is the ONLY provider here that is
  // not a worker client: `jsonMode` gates `setTokensProvider` on it, and JSON is
  // the one language with no `basic-languages` Monarch grammar to fall back on,
  // so switching it off would leave every .json file unstyled for nothing.
  const NO_PROVIDERS = {
    documentFormattingEdits: false,
    documentRangeFormattingEdits: false,
    completionItems: false,
    hovers: false,
    documentSymbols: false,
    colors: false,
    foldingRanges: false,
    diagnostics: false,
    selectionRanges: false,
  };

  function disableLanguageServices(monaco: Monaco) {
    const langs = monaco.languages;
    disableJson(langs);
    disableCssAndHtml(langs);
    disableScripts(langs);
  }
  function disableJson(langs: Monaco["languages"]) {
    langs.json?.jsonDefaults?.setModeConfiguration(NO_PROVIDERS);
    langs.json?.jsonDefaults?.setDiagnosticsOptions({
      validate: false,
      schemaValidation: "ignore",
    });
  }
  function disableCssAndHtml(langs: Monaco["languages"]) {
    langs.css?.cssDefaults?.setModeConfiguration(NO_PROVIDERS);
    langs.css?.cssDefaults?.setOptions({ validate: false });
    langs.html?.htmlDefaults?.setModeConfiguration(NO_PROVIDERS);
  }
  function disableScripts(langs: Monaco["languages"]) {
    for (const d of [langs.typescript?.typescriptDefaults, langs.typescript?.javascriptDefaults]) {
      d?.setModeConfiguration(NO_PROVIDERS);
      d?.setDiagnosticsOptions({
        noSemanticValidation: true,
        noSyntaxValidation: true,
        noSuggestionDiagnostics: true,
      });
    }
  }

  let booting: Promise<Monaco> | null = null;

  // One boot for the whole page. Resolves with the global `monaco`.
  function ready() {
    if (booting) return booting;
    booting = amdQuiet(window).then(bootMonaco);
    return booting;
  }

  function bootMonaco() {
    return new Promise<Monaco>((resolve, reject) => {
      // oxlint-disable-next-line typescript/no-unnecessary-condition -- another AMD loader has none
      if (typeof window.require !== "function" || window.require.config === undefined) {
        reject(new Error("monaco AMD loader is not on the page"));
        return;
      }
      window.require.config({ paths: { vs: "vendor/monaco/vs" } });
      window.require(
        ["vs/editor/editor.main"],
        () => {
          const monaco = window.monaco;
          defineTheme(monaco);
          // `.toml` is the one extension the workbench needs that Monaco does
          // not resolve natively; `ini`'s grammar covers [section] / key = value.
          monaco.languages.register({ id: "ini", extensions: [".toml"] });
          registerGrammars(monaco);
          disableLanguageServices(monaco);
          resolve(monaco);
        },
        reject,
      );
    });
  }

  // A model URI must be unique per open pane: `uid` is the viewer's monotonic
  // sequence, so reopening a closed tab (or the same path in the markdown raw
  // editor) cannot hit Monaco's "two models with the same URI" throw.
  //
  // `narrow` is the pane-width criterion the stylesheet's `@container viewer`
  // rules use (560px): the default gutter — line-number column, folding
  // margin, decorations — is ~60px, a tenth of a phone-width pane, so the
  // narrow shape trims it. The same options go through `updateOptions` when
  // a live pane crosses the threshold (a rotation, a split drag).
  function gutterOptions(narrow: boolean) {
    return narrow
      ? { lineNumbersMinChars: 3, folding: false, lineDecorationsWidth: 4, glyphMargin: false }
      : { lineNumbersMinChars: 5, folding: true, lineDecorationsWidth: 10, glyphMargin: false };
  }

  // The options every code editor shares, whether it owns its model (create)
  // or sits over another pane's (createOver): the two must render identically,
  // or a mirror would read as a different file.
  function editorOptions({ wordWrap, narrow }: { wordWrap?: string | undefined; narrow: boolean }) {
    return {
      ...gutterOptions(narrow),
      theme: "wb",
      // Monaco sizes itself from inline dimensions, so it does NOT reflow from
      // CSS the way CodeMirror 5 did: without this its own ResizeObserver, a
      // sidebar collapse or a window resize leaves the pane clipped and the
      // mouse-to-text mapping offset until the next tab switch — and the
      // detached popup, which has no tab bar, would never relayout at all.
      automaticLayout: true,
      readOnly: false,
      minimap: { enabled: false },
      wordBasedSuggestions: "off",
      quickSuggestions: false,
      wordWrap: wordWrap ?? "off",
      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fontSize: 13,
      lineNumbers: "on",
      renderLineHighlight: "line",
      matchBrackets: "always",
      scrollBeyondLastLine: false,
    };
  }

  function create(
    container: HTMLElement,
    { value, path, uid, project, wordWrap, narrow, readOnly }: CreateSpec,
  ) {
    const monaco = window.monaco;
    const uri = monaco.Uri.file("/" + uid + "/" + project + "/" + path);
    return monaco.editor.create(container, {
      model: monaco.editor.createModel(value, undefined, uri),
      ...editorOptions({ wordWrap, narrow }),
      ...(readOnly === true ? { readOnly } : {}),
    });
  }

  // A second editor over a model another editor already owns — the workbench's
  // mirror pane (ADR-0037 §3c). Two editors on one model is Monaco's own
  // primitive for "same text, independent scroll and cursor": one undo stack,
  // one `onDidChangeModelContent`, no new model. The caller owns the model's
  // lifetime and MUST dispose this editor before it; an editor over a disposed
  // model throws on its next render.
  function createOver(
    container: HTMLElement,
    model: MonacoModel,
    { wordWrap, narrow }: { wordWrap?: string | undefined; narrow: boolean },
  ) {
    const monaco = window.monaco;
    return monaco.editor.create(container, { model, ...editorOptions({ wordWrap, narrow }) });
  }

  // A side-by-side diff pane: HEAD on the left, the working tree on the right.
  // Monaco computes the diff itself from the two texts, so nothing on the Rust
  // side produces a patch. The two model URIs must DIFFER (Monaco throws on a
  // duplicate), hence the `head`/`work` segment — and `uid` still separates a
  // reopened tab from the closed one whose models are being torn down.
  // `narrow` as in create(): a diff pane has TWO gutters, so the default
  // ~60px is a fifth of a phone-width pane, and `IDiffEditorOptions` extends
  // the editor's, so the same `gutterOptions` reach both sides.
  function createDiff(
    container: HTMLElement,
    {
      original,
      modified,
      path,
      uid,
      project,
      narrow,
    }: Omit<CreateSpec, "value" | "wordWrap"> & { original: string; modified: string },
  ) {
    const monaco = window.monaco;
    const at = (side: string) =>
      monaco.Uri.file("/" + uid + "/" + side + "/" + project + "/" + path);
    const ed = monaco.editor.createDiffEditor(container, {
      ...gutterOptions(narrow),
      theme: "wb",
      // See create(): without Monaco's own ResizeObserver the panes stay clipped
      // through a sidebar collapse or a window resize.
      automaticLayout: true,
      readOnly: true,
      originalEditable: false,
      renderSideBySide: true,
      // `renderSideBySide: true` alone does NOT hold: Monaco's own default
      // `useInlineViewWhenSpaceIsLimited` silently swaps to the inline view under
      // `renderSideBySideInlineBreakpoint` (900px), so a narrow window would quietly
      // stop being the two-sided review this surface promises.
      useInlineViewWhenSpaceIsLimited: false,
      // The margin revert arrow WRITES to the modified side — read-only already
      // suppresses it, but this surface forbids the control outright.
      renderMarginRevert: false,
      // Unchanged regions collapse to a click-to-expand ruler: reviewing what the
      // agent wrote must not mean scrolling past what it left alone.
      hideUnchangedRegions: { enabled: true },
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fontSize: 13,
      lineNumbers: "on",
    });
    // Built into locals, not inline in the setModel argument: a throw from the
    // SECOND createModel would otherwise leave the editor and the first model
    // unreachable (the caller assigns `rec.ed` only after this returns, so
    // disposeEditor could never see them).
    let head;
    let work;
    try {
      head = monaco.editor.createModel(original, undefined, at("head"));
      work = monaco.editor.createModel(modified, undefined, at("work"));
    } catch (err) {
      head?.dispose();
      work?.dispose();
      ed.dispose();
      throw err;
    }
    ed.setModel({ original: head, modified: work });
    return ed;
  }

  return { ready, create, createOver, createDiff, gutterOptions, TOKENS };
})();

declare global {
  interface Window {
    /** The AMD loader of the vendored Monaco. */
    require: {
      (modules: string[], onLoad: () => void, onError: (error: Error) => void): void;
      config(options: { paths: { [prefix: string]: string } }): void;
    };
    monaco: Monaco;
  }
}
