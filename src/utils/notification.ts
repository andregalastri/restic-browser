import { Notification } from "@vaadin/notification";

// Attach the click handler to the rendered card, including its padding.
export function showNotification(...args: Parameters<typeof Notification.show>): Notification {
  const notification = Notification.show(...args);
  const renderContent = notification.renderer;
  if (renderContent) {
    notification.renderer = (root, instance) => {
      renderContent(root, instance);
      root.style.cursor = "pointer";
      root.onclick = () => instance.close();
    };
  }
  return notification;
}
