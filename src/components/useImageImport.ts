import { useState } from "react";
import { api, inTauri } from "../api";
import { IMAGE_FILTER, pickFile } from "../files";
import { useApp } from "../store";

/** Asks for a picture, copies it into the app's library and hands back its id. */
export function useImageImport(onImage: (id: string) => void) {
  const { toast } = useApp();
  const [working, setWorking] = useState<string | null>(null);

  async function run(label: string, make: () => Promise<string>, fail: string) {
    setWorking(label);
    try {
      onImage(await make());
    } catch (e) {
      toast("bad", fail, (e as Error).message);
    } finally {
      setWorking(null);
    }
  }

  async function importImage(title: string, sky = false) {
    const path = await pickFile(title, [IMAGE_FILTER]);
    if (!path) {
      if (!inTauri) toast("info", "Images open in the desktop app");
      return;
    }
    await run("Reading the image", () => api.importImage(path, sky), "That image could not be used");
  }

  return { working, run, importImage };
}
