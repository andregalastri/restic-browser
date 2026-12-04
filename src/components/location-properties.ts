import { MobxLitElement } from "@adobe/lit-mobx";
import { type DialogFilter, open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { type CSSResultGroup, css, html, nothing } from "lit";
import { customElement, property } from "lit/decorators.js";
import * as mobx from "mobx";

import { appState } from "../states/app-state";
import { showNotification } from "../utils/notification";
import { Location } from "../states/location";
import { decodeTextData } from "../utils/text-encoding";

import "@vaadin/horizontal-layout";
import "@vaadin/vertical-layout";
import "@vaadin/password-field";
import "@vaadin/item";
import "@vaadin/checkbox";
import "@vaadin/button";
import "@vaadin/select";
import "@vaadin/notification";

// -------------------------------------------------------------------------------------------------

// Credential display types.
enum CredentialDisplayType {
  Password,
  Text,
  File,
}

// Known credential display types. Defaults to "Password" when undefined.
const credentialDisplayTypes: Map<string, CredentialDisplayType> = new Map([
  ["AWS_ACCESS_KEY_ID", CredentialDisplayType.Text],
  ["AZURE_ACCOUNT_NAME", CredentialDisplayType.Text],
  ["B2_ACCOUNT_ID", CredentialDisplayType.Text],
  ["GOOGLE_PROJECT_ID", CredentialDisplayType.Text],
  ["GOOGLE_APPLICATION_CREDENTIALS", CredentialDisplayType.File],
  ["RESTIC_REST_USERNAME", CredentialDisplayType.Text],
]);

// Display labels only: Restic environment variable names remain unchanged.
const credentialLabels: Record<string, string> = {
  AWS_ACCESS_KEY_ID: "ID da chave de acesso da AWS",
  AWS_SECRET_ACCESS_KEY: "Chave de acesso secreta da AWS",
  AZURE_ACCOUNT_NAME: "Nome da conta do Azure",
  AZURE_ACCOUNT_KEY: "Chave da conta do Azure",
  B2_ACCOUNT_ID: "ID da conta do Backblaze B2",
  B2_ACCOUNT_KEY: "Chave da conta do Backblaze B2",
  GOOGLE_PROJECT_ID: "ID do projeto do Google",
  GOOGLE_APPLICATION_CREDENTIALS: "Arquivo de credenciais do Google",
  RESTIC_REST_USERNAME: "Usuário do servidor REST",
  RESTIC_REST_PASSWORD: "Senha do servidor REST",
};

// Dialog file filters for known file credentials. Defaults to "All files *.*".
const credentialFileFilters: Map<string, DialogFilter[]> = new Map([
  ["GOOGLE_APPLICATION_CREDENTIALS", [{ name: "json", extensions: ["json"] }]],
]);

// -------------------------------------------------------------------------------------------------

/**
 * Location properties form, part of the location dialog.
 */

@customElement("restic-browser-location-properties")
export class ResticBrowserLocationProperties extends MobxLitElement {
  // when false, all form fields are disabled
  @property({ type: Boolean })
  allowEditing: boolean = true;

  // get actual edited state of the location
  get location(): Location {
    return this._location;
  }

  @mobx.observable
  _location: Location = new Location();

  constructor() {
    super();
    mobx.makeObservable(this);

    // initialize from app state and auto-update on changes
    mobx.autorun(() => {
      this._location.setFromOtherLocation(appState.repoLocation);
    });

    // bind this to callbacks
    this._browseLocalRepositoryPath = this._browseLocalRepositoryPath.bind(this);
    this._browseCredentialsPath = this._browseCredentialsPath.bind(this);
    this._readRepositoryPasswordFile = this._readRepositoryPasswordFile.bind(this);
  }

  static override styles: CSSResultGroup = css`
    #layout {
      align-items: stretch; 
      width: 24rem; 
      max-width: 100%;      
    }
  `;

  render() {
    const locationTypes = appState.supportedLocationTypes;
    const locationInfo = locationTypes.find((v) => v.type === this._location.type);

    const locationType = html`
      <vaadin-select
        label="Tipo"
        .items=${locationTypes.map((v) => {
          return { label: v.displayName, value: v.type };
        })}
        .value=${this._location.type}
        .disabled=${!this.allowEditing}
        @change=${mobx.action((event: CustomEvent) => {
          this._location.type = (event.target as HTMLInputElement).value;
        })}
      ></vaadin-select>`;

    let pathLabel: string;
    switch (this._location.prefix) {
      default:
        pathLabel = "Caminho";
        break;
      case "rclone":
        pathLabel = "Destino remoto";
        break;
      case "sftp":
      case "rest":
        pathLabel = "URL";
        break;
      case "s3":
      case "b2":
      case "azure":
        pathLabel = "Bucket";
        break;
      case "gs":
        pathLabel = "Contêiner";
        break;
    }

    const locationPath = html`
      <vaadin-horizontal-layout style="width: 24rem">
        <vaadin-text-field style="width: 100%; margin-right: 4px;" 
          label=${pathLabel}
          required
          .disabled=${!this.allowEditing}
          value=${this._location.path}
          @change=${mobx.action((event: CustomEvent) => {
            this._location.path = (event.target as HTMLInputElement).value.trim();
            // ensure that the prefix is not included in the path
            const prefix = locationInfo?.prefix ? `${locationInfo.prefix}:` : "";
            if (prefix !== "") {
              if (this._location.path.startsWith(prefix)) {
                this._location.path = String(this._location.path).replace(prefix, "").trim();
              }
            }
          })}>
          <div slot="prefix">${locationInfo?.prefix ? `${locationInfo.prefix}:` : ""}
          </div>
        </vaadin-text-field>
        ${
          this._location.type === "local" && this.allowEditing
            ? html`<vaadin-button theme="primary" style="min-width: 7rem; flex-shrink: 0; margin-top: auto;"
                    @click=${this._browseLocalRepositoryPath}>Procurar</vaadin-button>`
            : nothing
        }
      </vaadin-horizontal-layout>
    `;

    const credentials = this._location.credentials.map((value) => {
      switch (credentialDisplayTypes.get(value.name)) {
        default:
          return html`
              <vaadin-password-field
                .i18n=${{ reveal: "Mostrar senha" }}
                label=${credentialLabels[value.name] || value.name}
                title=${value.name}
                required
                .disabled=${!this.allowEditing}
                value=${value.value}
                @change=${mobx.action((event: CustomEvent) => {
                  // NB: don't trim passwords. Spaces are allowed here...
                  value.value = (event.target as HTMLInputElement).value;
                })}
              ></vaadin-password-field>`;
        case CredentialDisplayType.Text:
          return html`
              <vaadin-text-field 
                label=${credentialLabels[value.name] || value.name}
                title=${value.name}
                required
                .disabled=${!this.allowEditing}
                value=${value.value}
                @change=${mobx.action((event: CustomEvent) => {
                  value.value = (event.target as HTMLInputElement).value.trim();
                })}
              ></vaadin-text-field>`;
        case CredentialDisplayType.File:
          return html`
              <vaadin-horizontal-layout style="width: 24rem">
                <vaadin-text-field 
                  style="width: 100%; margin-right: 4px;"
                  label=${credentialLabels[value.name] || value.name}
                  title=${value.name}
                  required
                  .disabled=${!this.allowEditing}
                  value=${value.value}
                  @change=${mobx.action((event: CustomEvent) => {
                    value.value = (event.target as HTMLInputElement).value.trim();
                  })}
                ></vaadin-text-field>
                ${
                  this.allowEditing
                    ? html`<vaadin-button theme="primary" style="min-width: 7rem; flex-shrink: 0; margin-top: auto;"
                            @click=${() => this._browseCredentialsPath(value.name)}>Procurar</vaadin-button>`
                    : nothing
                }
              </vaadin-horizontal-layout>`;
      }
    });

    const password =
      this._location.allowEmptyPassword === false
        ? html`
      <vaadin-horizontal-layout style="width: 24rem">
        <vaadin-password-field
          .i18n=${{ reveal: "Mostrar senha" }}
          style="width: 100%; margin-right: 4px;"
          label="Senha do repositório"
          required
          .disabled=${!this.allowEditing}
          value=${this._location.password}
          @change=${mobx.action((event: CustomEvent) => {
            // NB: don't trim passwords. Spaces are allowed here...
            this._location.password = (event.target as HTMLInputElement).value;
          })}
        >
        </vaadin-password-field>
        ${
          this.allowEditing
            ? html`<vaadin-button theme="primary" style="min-width: 7rem; flex-shrink: 0; margin-top: auto;"
            @click=${this._readRepositoryPasswordFile}>Ler arquivo</vaadin-button>`
            : nothing
        }
      </vaadin-horizontal-layout>`
        : nothing;

    const allowEmptyPassword = html`
      <vaadin-horizontal-layout style="width: 24rem">
        <vaadin-checkbox 
          id="checkbox" 
          label="Usar senha vazia"
          .checked=${this._location.allowEmptyPassword}
          .disabled=${!this.allowEditing}
          @change=${mobx.action((event: CustomEvent) => {
            this._location.allowEmptyPassword = (event.target as HTMLInputElement).checked;
          })}
        ></vaadin-checkbox>
      </vaadin-horizontal-layout>
    `;

    const insecureTsl =
      this._location.type !== "local"
        ? html`
      <vaadin-horizontal-layout>
        <vaadin-form-item style="margin-top: 10.5px;">
          <vaadin-checkbox 
            id="checkbox" 
            label="Ignorar verificação do certificado TLS"
            .checked=${this._location.insecureTls}
            .disabled=${!this.allowEditing}
            @change=${mobx.action((event: CustomEvent) => {
              this._location.insecureTls = (event.target as HTMLInputElement).checked;
            })}
          ></vaadin-checkbox>
        </vaadin-form-item>`
        : nothing;

    return html`
      <vaadin-vertical-layout id="layout">
        ${locationType}
        ${locationPath}
        ${credentials}
        ${password} 
        ${allowEmptyPassword}
        ${insecureTsl}
      </vaadin-vertical-layout>
    `;
  }

  private _browseLocalRepositoryPath() {
    open({
      directory: true,
      multiple: false,
      title: "Selecione a pasta raiz de um repositório Restic",
    })
      .then((directory) => {
        if (Array.isArray(directory)) {
          if (directory.length > 0) {
            directory = directory[0];
          } else {
            directory = null;
          }
        }
        if (directory != null) {
          mobx.runInAction(() => {
            this._location.path = directory as string;
          });
        }
      })
      .catch((err) => {
        showNotification(
          `Não foi possível abrir a janela de seleção de arquivos: '${err.message || err}'`,
          {
            position: "bottom-center",
            theme: "error",
            duration: 3000,
          },
        );
      });
  }

  private _browseCredentialsPath(credential_name: string) {
    open({
      directory: false,
      multiple: false,
      filters: credentialFileFilters.get(credential_name),
      title: "Selecione o arquivo JSON de credenciais do Google",
    })
      .then((file) => {
        if (Array.isArray(file)) {
          if (file.length > 0) {
            file = file[0];
          } else {
            file = null;
          }
        }
        if (file != null) {
          mobx.runInAction(() => {
            const credential = this._location.credentials.find(
              (item) => item.name === credential_name,
            );
            if (credential) {
              credential.value = file as string;
            }
          });
        }
      })
      .catch((err) => {
        showNotification(
          `Não foi possível abrir a janela de seleção de arquivos: '${err.message || err}'`,
          {
            position: "bottom-center",
            theme: "error",
            duration: 3000,
          },
        );
      });
  }

  private _readRepositoryPasswordFile() {
    open({
      multiple: false,
      title: "Selecione o arquivo que contém a senha do repositório",
      directory: false,
    })
      .then(
        mobx.action((file) => {
          if (Array.isArray(file)) {
            if (file.length > 0) {
              file = file[0];
            } else {
              file = null;
            }
          }
          if (file != null) {
            readFile(file)
              .then((fileContent) => {
                mobx.action((fileContent: Uint8Array) => {
                  // restic's `readText` impl supports BOM headers and also trims, so we should too
                  const textContent = decodeTextData(fileContent);
                  this._location.password = textContent.trim();
                })(fileContent);
              })
              .catch((err) => {
                showNotification(
                  `Não foi possível ler o arquivo de senha: '${err.message || err}'`,
                  {
                    position: "bottom-center",
                    theme: "error",
                    duration: 3000,
                  },
                );
              });
          }
        }),
      )
      .catch((err) => {
        showNotification(
          `Não foi possível abrir a janela de seleção de arquivos: '${err.message || err}'`,
          {
            position: "bottom-center",
            theme: "error",
            duration: 3000,
          },
        );
      });
  }
}

// -------------------------------------------------------------------------------------------------

declare global {
  interface HTMLElementTagNameMap {
    "restic-browser-location-properties": ResticBrowserLocationProperties;
  }
}
