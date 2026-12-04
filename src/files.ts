// File dialogs. In a plain browser preview there is no file system, so they return null.
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { inTauri } from "./api";

export const IMAGE_FILTER = { name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "bmp", "tga", "dds"] };

export const AUDIO_FILTER = { name: "Sounds", extensions: ["wav", "mp3", "ogg", "flac", "wem"] };

export async function pickFile(title: string, filters: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!inTauri) return null;
  const r = await open({ title, multiple: false, directory: false, filters });
  return typeof r === "string" ? r : null;
}

export async function pickFolder(title: string): Promise<string | null> {
  if (!inTauri) return null;
  const r = await open({ title, multiple: false, directory: true });
  return typeof r === "string" ? r : null;
}

export async function saveFile(title: string, defaultPath: string, filters: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!inTauri) return null;
  return (await save({ title, defaultPath, filters })) ?? null;
}

export async function openLink(url: string) {
  if (inTauri) await openUrl(url);
  else window.open(url, "_blank", "noopener");
}

export async function reveal(path: string) {
  if (inTauri) await revealItemInDir(path);
}
