import { Dock, Overlays, Rail, Titlebar } from "./components/shell";
import { useApp } from "./store";
import { ItemsPage } from "./pages/Items";
import { DecalsPage } from "./pages/Decals";
import { BallPage } from "./pages/Ball";
import { BoostPage } from "./pages/Boost";
import { MapsPage } from "./pages/Maps";
import { PluginsPage } from "./pages/Plugins";
import { PacksPage } from "./pages/Packs";
import { PresetsPage } from "./pages/Presets";
import { SettingsPage } from "./pages/Settings";
import { PicturesPage } from "./pages/Pictures";
import { SkiesPage } from "./pages/Skies";
import { SoundsPage } from "./pages/Sounds";
import { StatsPage } from "./pages/Stats";
import { MiscPage } from "./pages/Misc";

export function App() {
  const { st, page } = useApp();
  return (
    <div className="app">
      <div className="ambient" aria-hidden />
      <Titlebar />
      <Rail />
      <main className="main">
        {!st ? (
          <div className="load-veil">Reading your Rocket League setup</div>
        ) : page === "items" ? (
          <ItemsPage />
        ) : page === "decals" ? (
          <DecalsPage />
        ) : page === "ball" ? (
          <BallPage />
        ) : page === "boost" ? (
          <BoostPage />
        ) : page === "pictures" ? (
          <PicturesPage />
        ) : page === "skies" ? (
          <SkiesPage />
        ) : page === "sounds" ? (
          <SoundsPage />
        ) : page === "maps" ? (
          <MapsPage />
        ) : page === "plugins" ? (
          <PluginsPage />
        ) : page === "packs" ? (
          <PacksPage />
        ) : page === "presets" ? (
          <PresetsPage />
        ) : page === "stats" ? (
          <StatsPage />
        ) : page === "misc" ? (
          <MiscPage />
        ) : (
          <SettingsPage />
        )}
      </main>
      <Dock />
      <Overlays />
    </div>
  );
}
