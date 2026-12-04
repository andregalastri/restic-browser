import { Notification } from "@vaadin/notification";
import { html } from "lit";

export function showNotification(
  contents: Parameters<typeof Notification.show>[0],
  options?: Parameters<typeof Notification.show>[1],
): Notification {
  const notification: Notification = Notification.show(
    html`
      <div style="display: flex; align-items: center; gap: 12px;">
        <div style="min-width: 0; overflow-wrap: anywhere;">${contents}</div>
        <button type="button" title="Fechar" aria-label="Fechar notificação" tabindex="-1"
          style="display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0;
            width: 24px; height: 24px; padding: 3px; border: 0; border-radius: 4px;
            background: transparent; color: inherit; cursor: pointer;"
          @click=${() => notification.close()}>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none"
            stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
            <path d="M6 6L18 18M18 6L6 18"></path>
          </svg>
        </button>
      </div>
    `,
    options,
  );
  return notification;
}
