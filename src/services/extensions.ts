/** Typed Tauri boundary for the backend-owned Extensions catalogue and installs. */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface ExtensionCatalogueItem {
  id: string;
  name: string;
  publisher: string;
  publisherDomain: string;
  certifiedPublisher: boolean;
  version: string;
  description: string;
  categories: string[];
  keywords: string[];
  supportedPlatforms: string[];
  supported: boolean;
  executableDirectories: string[];
  executables: string[];
  components: string[];
  installationType: string;
  source: string;
}

export interface InstalledExtension {
  id: string;
  version: string;
  installDirectory: string;
  executableDirectories: string[];
  executables: string[];
  archiveSha256: string;
  installedAt: string;
}

export interface ExtensionProgress {
  id: string;
  phase: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export function getExtensionCatalogue(): Promise<ExtensionCatalogueItem[]> {
  return invoke("extensions_catalogue");
}

export function getInstalledExtensions(): Promise<InstalledExtension[]> {
  return invoke("extensions_installed");
}

export function installExtension(id: string): Promise<InstalledExtension> {
  return invoke("extensions_install", { id });
}

export function uninstallExtension(id: string): Promise<void> {
  return invoke("extensions_uninstall", { id });
}

export function onExtensionProgress(handler: (progress: ExtensionProgress) => void): Promise<UnlistenFn> {
  return listen<ExtensionProgress>("ace:extension-progress", (event) => handler(event.payload));
}
