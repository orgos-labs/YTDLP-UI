import { isLink, send } from "../../lib/send";

const url = decodeURIComponent(location.hash.slice(1));
const status = document.querySelector("#status")!;
const retry = document.querySelector<HTMLButtonElement>("#retry")!;

document.querySelector("#link")!.textContent = url;
retry.hidden = !isLink(url);
retry.addEventListener("click", async () => {
  retry.disabled = true;
  const result = await send(url, (host, message) => browser.runtime.sendNativeMessage(host, message));
  retry.disabled = false;
  status.textContent = result === "sent" ? "Sent. You can close this tab." : "Still not connected. Check the steps above.";
});
