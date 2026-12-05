import { MobxLitElement } from "@adobe/lit-mobx";
import { css, html } from "lit";
import { customElement, state } from "lit/decorators.js";

import { appState } from "./states/app-state";

import "./components/app-footer";
import "./components/app-header";
import "./components/file-list";
import "./components/snapshot-list";
import "./components/location-dialog";
import "./components/location-password-dialog";
import "./components/error-message";

import "@vaadin/vertical-layout";
import "@vaadin/split-layout";

// -------------------------------------------------------------------------------------------------

// Main app layout.

@customElement("restic-browser-app")
export class ResticBrowserApp extends MobxLitElement {
  @state()
  private _showLocationDialog: boolean = false;

  static styles = css`
    #layout {
       align-items: stretch; 
       width: 100vw; 
       height: 100%;
    }
    #error {
       height: 100%;
       align-items: center;
       justify-content: center;
    }
    #footer {
      height: auto;
    }
    #split {
      height: 100%;
      width: 100vw;
    }
    #snapshots {
      height: 30%;
      min-height: 25%;
    }
    #filelist {
      height: 70%;
      min-height: 25%;
    }
    #footer {
      height: 44px;
    }
  `;

  render() {
    if (appState.needsRepositoryPassword) {
      return html`
        <restic-browser-location-password-dialog
          .onClose=${(password: string) => {
            appState.setRepositoryPassword(password);
            appState.setNeedsRepositoryPassword(false);
            appState.openRepository();
          }}
          .onCancel=${() => {
            appState.setNeedsRepositoryPassword(false);
            this._showLocationDialog = true;
          }}>
        </restic-browser-location-password-dialog>
      `;
    }
    if (this._showLocationDialog) {
      // repository location dialog
      return html`
        <restic-browser-location-dialog 
          .onClose=${() => {
            this._showLocationDialog = false;
            appState.openRepository();
          }}
          .onCancel=${() => {
            this._showLocationDialog = false;
          }}>
        </restic-browser-location-dialog>
      `;
    } else {
      // repository error or browser content
      const appHeader = html`
        <restic-browser-app-header id="header" 
          .openRepositoryClick=${() => {
            this._showLocationDialog = true;
          }}
          .refreshRepositoryClick=${() => {
            appState.openRepository();
          }}
        >
        </restic-browser-app-header>
      `;
      // repository error
      if (appState.repoError || !appState.repoLocation.path) {
        const errorMessage = appState.repoError
          ? `Não foi possível abrir o repositório: ${appState.repoError}`
          : "Nenhum repositório selecionado";
        return html`
          <vaadin-vertical-layout id="layout">
            ${appHeader}
            <vaadin-horizontal-layout id="error">
              <restic-browser-error-message 
                  type=${appState.repoError ? "error" : "info"} 
                  message=${errorMessage}>
              </restic-browser-error-message>
            </vaadin-horizontal-layout>
          </vaadin-vertical-layout>
        `;
      } else {
        // repository browser layout
        return html`
          <vaadin-vertical-layout id="layout">
            ${appHeader}
            <vaadin-split-layout id="split" orientation="vertical" theme="small">
            <restic-browser-snapshot-list id="snapshots"></restic-browser-snapshot-list>
              <restic-browser-file-list id="filelist"></restic-browser-file-list>
            </vaadin-split-layout> 
            <restic-browser-app-footer id="footer"></restic-browser-app-footer>
          </vaadin-vertical-layout>
        `;
      }
    }
  }
}

// -------------------------------------------------------------------------------------------------

declare global {
  interface HTMLElementTagNameMap {
    "restic-browser-app": ResticBrowserApp;
  }
}
