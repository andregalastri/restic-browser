import { MobxLitElement } from "@adobe/lit-mobx";
import type {
  Grid,
  GridActiveItemChangedEvent,
  GridCellFocusEvent,
  GridColumn,
  GridItemModel,
} from "@vaadin/grid";
import { Notification } from "@vaadin/notification";
import { css, html, type PropertyValues, render } from "lit";
import { customElement, query, state } from "lit/decorators.js";
import * as mobx from "mobx";
import prettyBytes from "pretty-bytes";

import { resticApp } from "../backend/app";
import type { restic } from "../backend/restic";
import { appState } from "../states/app-state";

import "./error-message";
import "./spinner";

import "@vaadin/grid";
import "@vaadin/grid/vaadin-grid-sort-column.js";
import "@vaadin/text-field";
import "@vaadin/button";
import "@vaadin/notification";

import { FileListDataProvider } from "./file-list-data-provider";

// -------------------------------------------------------------------------------------------------

// File list / table.

@customElement("restic-browser-file-list")
export class ResticBrowserFileList extends MobxLitElement {
  @mobx.observable
  private _rootPath: string = "";

  // NB: not a state or observable: data-provider update is manually triggered
  private _fileDataProvider = new FileListDataProvider();

  @state()
  private _fetchError: string = "";

  @state()
  private _selectedFiles: restic.File[] = [];
  private _selectedItemsClicked = new Set<string>();

  @query("#grid")
  private _grid!: Grid<restic.File> | null;
  private _recalculateColumnWidths: boolean = false;

  private _actionDisposers: mobx.IReactionDisposer[] = [];

  constructor() {
    super();
    mobx.makeObservable(this);

    // bind context for renderers
    this._pathRenderer = this._pathRenderer.bind(this);
    this._nameRenderer = this._nameRenderer.bind(this);
    this._modeRenderer = this._modeRenderer.bind(this);
    this._cTimeRenderer = this._cTimeRenderer.bind(this);
    this._mTimeRenderer = this._mTimeRenderer.bind(this);
    this._aTimeRenderer = this._aTimeRenderer.bind(this);
  }

  connectedCallback(): void {
    super.connectedCallback();
    // fetch file list on repo path, snapshot or root dir changes
    this._actionDisposers.push(
      mobx.reaction(
        () =>
          appState.repoLocation.type +
          ":" +
          appState.repoLocation.path +
          ":" +
          appState.selectedSnapshotID +
          ":" +
          this._rootPath,
        () => {
          this._fetchFiles();
        },
        { fireImmediately: true },
      ),
    );
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    for (const disposer of this._actionDisposers) {
      disposer();
    }
    this._actionDisposers = [];
  }

  @mobx.action
  private _setRootPath(newPath: string): void {
    this._rootPath = newPath;
  }

  private _openFile(file: restic.File): void {
    appState.openFile(file).catch((err) => {
      Notification.show(`Não foi possível abrir o arquivo do backup: ${err.message || err}`, {
        position: "middle",
        theme: "error",
        duration: 10000,
      });
    });
  }

  private _recoverFile(file: restic.File, originalLocation: boolean): void {
    appState
      .restoreFile(file, originalLocation)
      .then((path) => {
        if (path) {
          Notification.show(
            html`<p>
            Cópia recuperada em
            <a href=${path} @click=${(event: Event) => {
              event.preventDefault();
              resticApp.openFileOrUrl(path).catch(() => {});
            }}>${path}</a>
          </p>`,
            {
              position: "bottom-center",
              duration: 15000,
              theme: "info",
            },
          );
        }
      })
      .catch((err) => {
        Notification.show(`Não foi possível recuperar '${file.name}': ${err.message || err}`, {
          position: "middle",
          theme: "error",
          duration: 15000,
        });
      });
  }

  private _parentRootPath(path: string): string | undefined {
    let rootPath = path.trim();
    if (rootPath && rootPath !== "/") {
      if (rootPath.endsWith("/")) {
        rootPath = rootPath.substring(0, rootPath.length - 1);
      }
      return rootPath.substring(0, rootPath.lastIndexOf("/")) || "/";
    }
    return undefined;
  }

  private _fetchFiles() {
    if (!appState.selectedSnapshotID) {
      this._fetchError = "Nenhuma versão do backup selecionada";
      this._selectedFiles = [];
      this._fileDataProvider.files = [];
      return;
    }
    // memorize rootpath we're fetching files for
    const rootPath = this._rootPath;
    appState
      .fetchFiles(rootPath)
      .then((files) => {
        const normalizedRootPath = rootPath.replace(/\\/g, "/");
        // remove . entry
        files = files.filter((f) => f.path.replace(/\\/g, "/") !== normalizedRootPath);
        // add .. entry
        const parentRootPath = this._parentRootPath(rootPath);
        if (parentRootPath) {
          files.push({ name: "..", type: "dir", path: parentRootPath });
        }
        // assign and request data provider update
        this._selectedFiles = [];
        this._fileDataProvider.files = files;
        if (this._grid) {
          this._grid.clearCache();
        }
        // request auto column width update
        this._recalculateColumnWidths = true;
        // reset fetch errors - if any
        this._fetchError = "";
      })
      .catch((error) => {
        this._fetchError = error.message || String(error);
        this._selectedFiles = [];
        this._fileDataProvider.files = [];
      });
  }

  private _activeItemChanged(e: GridActiveItemChangedEvent<restic.File>) {
    const item = e.detail.value;
    // don't deselect selected itesm
    if (item) {
      this._selectedFiles = [item];
    }
    // double click handling
    const doubleClickItem = this._selectedFiles.length ? this._selectedFiles[0] : undefined;
    if (doubleClickItem) {
      if (this._selectedItemsClicked.has(doubleClickItem.path)) {
        if (doubleClickItem.type === "dir") {
          this._setRootPath(doubleClickItem.path);
        } else {
          this._openFile(doubleClickItem);
        }
      }
      this._selectedItemsClicked.add(doubleClickItem.path);
      setTimeout(() => {
        this._selectedItemsClicked.delete(doubleClickItem.path);
      }, 500);
    }
  }

  private _cellFocusChanged(event: GridCellFocusEvent<restic.File>) {
    // auto-select rows on cell focus navigation
    if (event.detail.context?.item) {
      this._selectedFiles = [event.detail.context.item];
    }
  }

  private _keyDownHandler(event: KeyboardEvent) {
    const selectedFile = this._selectedFiles.length ? this._selectedFiles[0] : undefined;
    if (!selectedFile) {
      return;
    }

    const isOpenFileShortcut =
      !event.ctrlKey && (["Space", "Enter"].includes(event.code) || event.key === "o");

    const isRecoverElsewhereShortcut = !event.ctrlKey && ["d"].includes(event.key);

    const isRecoverOriginalShortcut = !event.ctrlKey && ["r"].includes(event.key);

    if (isOpenFileShortcut) {
      if (selectedFile.type === "dir") {
        this._setRootPath(selectedFile.path);
      } else {
        this._openFile(selectedFile);
      }
      event.preventDefault();
    } else if (isRecoverElsewhereShortcut) {
      if (selectedFile.name !== "..") {
        this._recoverFile(selectedFile, false);
        event.preventDefault();
      }
    } else if (isRecoverOriginalShortcut) {
      if (selectedFile.name !== "..") {
        this._recoverFile(selectedFile, true);
        event.preventDefault();
      }
    }
  }

  private _pathRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    const recoverElsewhereButton = html`
      <vaadin-button
          .tabindex=${null}
          title="Recuperar em outra pasta… (D) — cria uma cópia com o código da versão do backup"
          aria-label="Recuperar em outra pasta"
          theme="small secondary icon"
          style="height: 1.5rem; margin: unset; padding: 0;"
          @click=${() => this._recoverFile(model.item, false)}>
        <vaadin-icon icon="vaadin:download"></vaadin-icon>
      </vaadin-button>
    `;
    const recoverOriginalButton = html`
      <vaadin-button
          .tabindex=${null}
          title="Recuperar na pasta original (R) — cria uma cópia com o código da versão do backup"
          aria-label="Recuperar na pasta original"
          theme="small secondary icon"
          style="height: 1.5rem; margin: unset; padding: 0;"
          @click=${() => this._recoverFile(model.item, true)}>
        <vaadin-icon icon="vaadin:time-backward"></vaadin-icon>
      </vaadin-button>
    `;
    if (model.item.type === "dir") {
      const setRootpathButton = html`
        <vaadin-button
          .tabindex=${null}
          title="Abrir pasta"
          theme="small primary icon"
          style="height: 1.5rem; margin: unset; padding: 0;"
          @click=${() => this._setRootPath(model.item.path)}>
          <vaadin-icon icon="vaadin:level-right"></vaadin-icon>
        </vaadin-button>
      `;
      if (model.item.name === "..") {
        render(
          html`
            ${setRootpathButton}
          `,
          root,
        );
      } else {
        render(
          html`
            ${setRootpathButton}
            ${recoverElsewhereButton}
            ${recoverOriginalButton}
          `,
          root,
        );
      }
    } else {
      render(
        html`
          <vaadin-button
              .tabindex=${null}
              title="Abrir arquivo com o aplicativo padrão do sistema (O, Espaço ou Enter)"
              theme="small secondary icon"
              style="height: 1.5rem; margin: unset;padding: 0;"
              @click=${() => this._openFile(model.item)}>
            <vaadin-icon icon="lumo:eye"></vaadin-icon>
          </vaadin-button>
          ${recoverElsewhereButton}
          ${recoverOriginalButton}
        `,
        root,
      );
    }
  }

  private _nameRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    if (model.item.type === "dir") {
      render(
        html`
          <vaadin-button
              .tabindex=${null}
              theme="small tertiary icon"
              style="height: 1.25rem; margin: unset; padding: 0;">
            <vaadin-icon icon="vaadin:folder"
              style="margin-bottom: 2px; color: var(--lumo-contrast-50pct);">
            </vaadin-icon>
          </vaadin-button>
          ${model.item.name}
        `,
        root,
      );
    } else {
      render(html`${model.item.name}`, root);
    }
  }

  private _sizeRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    render(
      html`
        ${model.item.size ? prettyBytes(model.item.size, { locale: "pt-BR" }) : "-"}
      `,
      root,
    );
  }

  private _modeRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    render(
      html`
        ${model.item.mode ? (model.item.mode & 0xffff).toString(8) : "-"}
      `,
      root,
    );
  }

  private _aTimeRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    render(
      html`
        ${model.item.atime ? new Date(model.item.atime).toLocaleString("pt-BR") : "-"}
      `,
      root,
    );
  }

  private _cTimeRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    render(
      html`
        ${model.item.ctime ? new Date(model.item.ctime).toLocaleString("pt-BR") : "-"}
      `,
      root,
    );
  }

  private _mTimeRenderer(
    root: HTMLElement,
    _column: GridColumn<restic.File>,
    model: GridItemModel<restic.File>,
  ) {
    render(
      html`
        ${model.item.mtime ? new Date(model.item.mtime).toLocaleString("pt-BR") : "-"}
      `,
      root,
    );
  }

  static styles = css`
    :host {
      display: flex;
      flex-direction: column;
    }
    #header {
      align-items: center;
      background: var(--lumo-shade-10pct);
      padding: 4px;
    }
    #header #title {
      flex: 0;
      margin: 0px 10px;
      padding: 4px 0px;
     }
    #header #rootPath {
      flex: 1;
      padding: unset;
      padding-left: 4px;
      padding-right: 4px;
    }
    #loading {
      height: 100%;
      align-items: center;
      justify-content: center;
    }
    #grid {
      height: unset;
      flex: 1;
      margin: 0px 8px;
    }
  `;

  updated(changedProperties: PropertyValues) {
    super.updated(changedProperties);
    // apply auto column width updates after content got rendered
    if (this._recalculateColumnWidths) {
      this._recalculateColumnWidths = false;
      if (this._grid) {
        this._grid.recalculateColumnWidths();
        // auto-focus a cell to ease keyboard navigation, if none is focused
        const gridItems = this._grid.shadowRoot?.getElementById("items");
        if (gridItems) {
          const firstSelectableCell = gridItems.querySelector("[tabindex='0']");
          if (firstSelectableCell) {
            (firstSelectableCell as HTMLElement).focus();
          }
        }
      }
    }
  }

  render() {
    const header = html`
      <vaadin-horizontal-layout id="header">
        <strong id="title">Arquivos</strong>
        <vaadin-button id="rootPathButton" title="Ir para a pasta anterior" aria-label="Ir para a pasta anterior" theme="icon small secondary"
            @click=${() => this._setRootPath(this._parentRootPath(this._rootPath) || "/")}
            .disabled=${!this._parentRootPath(this._rootPath)}
            .hidden=${!appState.selectedSnapshotID}>
          ${
            appState.isLoadingFiles
              ? html`<restic-browser-spinner size="16px" style="margin: 0 2px;"></restic-browser-spinner>`
              : html`<vaadin-icon icon="vaadin:level-up"></vaadin-icon>`
          }
        </vaadin-button>
        <vaadin-text-field
          id="rootPath"
          aria-label="Caminho da pasta no backup"
          theme="small"
          placeholder="/"
          value=${this._rootPath}
          .disabled=${appState.isLoadingFiles > 0}
          .hidden=${!appState.selectedSnapshotID}
          @change=${(event: CustomEvent) => {
            this._setRootPath((event.target as HTMLInputElement).value);
          }}
          clear-button-visible
        >
          <vaadin-icon slot="prefix" icon="vaadin:folder"></vaadin-icon>
        </vaadin-text-field>
      </vaadin-horizontal-layout>
    `;

    if (this._fetchError && appState.isLoadingFiles === 0) {
      let errorMessage = this._fetchError;
      if (appState.selectedSnapshotID) {
        errorMessage = `Não foi possível carregar os arquivos: ${errorMessage}`;
      }
      return html`
        ${header}
        <restic-browser-error-message
          type=${appState.selectedSnapshotID ? "error" : "info"}
          message=${errorMessage}>
        </restic-browser-error-message>
      `;
    }

    return html`
      ${header}
      <vaadin-grid
        id="grid"
        theme="compact no-border small"
        .dataProvider=${this._fileDataProvider.provider}
        .selectedItems=${this._selectedFiles}
        @active-item-changed=${this._activeItemChanged}
        @cell-focus=${this._cellFocusChanged}
        @keydown=${this._keyDownHandler}
      >
        <vaadin-grid-column .flexGrow=${0} .autoWidth=${true} path="path" header=""
          .renderer=${this._pathRenderer}></vaadin-grid-column>
          <vaadin-grid-sort-column .flexGrow=${1} path="name" header="Nome" direction="asc"
          .renderer=${this._nameRenderer}></vaadin-grid-sort-column>
        <vaadin-grid-sort-column .flexGrow=${0} .width=${"6rem"} path="size" header="Tamanho"
          .renderer=${this._sizeRenderer}></vaadin-grid-sort-column>
        <vaadin-grid-sort-column .flexGrow=${0} .autoWidth=${true} path="mode" header="Permissões"
          .renderer=${this._modeRenderer}></vaadin-grid-sort-column>
        <vaadin-grid-sort-column .flexGrow=${0} .autoWidth=${true} path="mtime" header="Modificação"
          .renderer=${this._mTimeRenderer}></vaadin-grid-sort-column>
        <vaadin-grid-sort-column .flexGrow=${0} .autoWidth=${true} path="atime" header="Último acesso"
          .renderer=${this._aTimeRenderer}></vaadin-grid-sort-column>
        <vaadin-grid-sort-column .flexGrow=${0} .autoWidth=${true} path="ctime" header="Alteração (ctime)"
          .renderer=${this._cTimeRenderer}></vaadin-grid-sort-column>
      </vaadin-grid>
    `;
  }
}

// -------------------------------------------------------------------------------------------------

declare global {
  interface HTMLElementTagNameMap {
    "restic-browser-file-list": ResticBrowserFileList;
  }
}
