/** @file Native ACE Extensions browser backed by the Rust extension manager. */
import { useEffect, useMemo, useState } from "react";
import { ArrowLeft, BadgeCheck, Blocks, Download, Search, Trash2 } from "lucide-react";
import {
  getExtensionCatalogue,
  getInstalledExtensions,
  installExtension,
  onExtensionProgress,
  uninstallExtension,
  type ExtensionCatalogueItem,
  type ExtensionProgress,
  type InstalledExtension,
} from "../services/extensions";

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function publisherLine(extension: ExtensionCatalogueItem) {
  return (
    <span className="extension-publisher">
      <span>{extension.publisher}</span>
      {extension.certifiedPublisher && extension.publisherDomain === "realitystudios.com" && (
        <BadgeCheck size={13} aria-label="ACE certified publisher" />
      )}
    </span>
  );
}

function extensionMark(extension: ExtensionCatalogueItem) {
  return extension.id === "realitystudios.python" ? "PY" : "JS";
}

export default function ExtensionsView() {
  const [catalogue, setCatalogue] = useState<ExtensionCatalogueItem[]>([]);
  const [installed, setInstalled] = useState<InstalledExtension[]>([]);
  const [catalogueError, setCatalogueError] = useState<string | null>(null);
  const [installedError, setInstalledError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [progress, setProgress] = useState<ExtensionProgress | null>(null);
  const [operationError, setOperationError] = useState<string | null>(null);
  const [restartRequired, setRestartRequired] = useState(false);

  const refreshInstalled = async () => {
    try {
      setInstalled(await getInstalledExtensions());
      setInstalledError(null);
    } catch (error) {
      setInstalledError(String(error));
    }
  };

  useEffect(() => {
    let disposed = false;
    void getExtensionCatalogue().then((items) => {
      if (!disposed) {
        setCatalogue(items);
        setCatalogueError(null);
      }
    }).catch((error: unknown) => {
      if (!disposed) setCatalogueError(String(error));
    });
    void getInstalledExtensions().then((items) => {
      if (!disposed) {
        setInstalled(items);
        setInstalledError(null);
      }
    }).catch((error: unknown) => {
      if (!disposed) setInstalledError(String(error));
    });
    let unlisten: (() => void) | undefined;
    void onExtensionProgress((next) => {
      if (!disposed) setProgress(next);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch((error: unknown) => {
      if (!disposed) setOperationError(`Could not subscribe to install progress: ${String(error)}`);
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const installedById = useMemo(() => new Map(installed.map((entry) => [entry.id, entry])), [installed]);
  const normalizedQuery = query.trim().toLocaleLowerCase();
  const matches = (extension: ExtensionCatalogueItem) => {
    if (!normalizedQuery) return true;
    return [extension.name, extension.publisher, extension.publisherDomain, extension.description,
      ...extension.keywords, ...extension.categories, ...extension.supportedPlatforms]
      .join(" ").toLocaleLowerCase().includes(normalizedQuery);
  };
  const searchResults = catalogue.filter(matches);
  const installedCards = catalogue.filter((extension) => installedById.has(extension.id) && matches(extension));
  const recommendedCards = catalogue.filter((extension) => !installedById.has(extension.id) && matches(extension));
  const selected = catalogue.find((extension) => extension.id === selectedId) ?? null;
  const selectedInstallation = selected ? installedById.get(selected.id) : undefined;
  const selectedSupported = selected?.supported ?? false;

  const handleInstall = async (extension: ExtensionCatalogueItem) => {
    if (busyId) return;
    setBusyId(extension.id);
    setOperationError(null);
    setProgress({ id: extension.id, phase: "preparing", downloadedBytes: 0, totalBytes: null, percent: null });
    try {
      await installExtension(extension.id);
      await refreshInstalled();
      setRestartRequired(true);
    } catch (error) {
      setOperationError(String(error));
    } finally {
      setBusyId(null);
    }
  };

  const handleUninstall = async (extension: ExtensionCatalogueItem) => {
    await handleUninstallById(extension.id, extension.name);
  };

  const handleUninstallById = async (id: string, name: string) => {
    if (busyId || !window.confirm(`Uninstall ${name} from ACE?`)) return;
    setBusyId(id);
    setOperationError(null);
    try {
      await uninstallExtension(id);
      await refreshInstalled();
      setRestartRequired(true);
    } catch (error) {
      setOperationError(String(error));
    } finally {
      setBusyId(null);
    }
  };

  const renderCard = (extension: ExtensionCatalogueItem, isInstalled: boolean) => (
    <article className="extension-card" key={extension.id}>
      <button type="button" className="extension-card-main" onClick={() => setSelectedId(extension.id)}>
        <span className="extension-artwork" aria-hidden="true">{extensionMark(extension)}</span>
        <span className="extension-card-copy">
          <strong>{extension.name}</strong>
          {publisherLine(extension)}
          <span className="extension-card-description">{extension.description}</span>
        </span>
      </button>
      <div className="extension-card-actions">
        {isInstalled ? <span className="extension-installed-label">Installed</span> : (
          <button type="button" className="extension-action-button" disabled={!extension.supported || Boolean(busyId)} onClick={() => void handleInstall(extension)}>
            {busyId === extension.id ? "Installing…" : "Install"}
          </button>
        )}
      </div>
    </article>
  );

  return (
    <section className="extensions-view" aria-label="Extensions">
      <header className="extensions-header">
        <h2><Blocks size={16} aria-hidden="true" /> Extensions</h2>
        <label className="extensions-search">
          <Search size={14} aria-hidden="true" />
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search extensions" aria-label="Search extensions" />
        </label>
      </header>

      {restartRequired && <p className="extensions-restart-note">Restart ACE to activate dependency changes in newly launched processes.</p>}
      {operationError && <p className="extensions-error" role="alert">{operationError}</p>}

      {selected ? (
        <div className="extension-details">
          <button type="button" className="extension-back-button" onClick={() => setSelectedId(null)}><ArrowLeft size={14} aria-hidden="true" /> Back to Extensions</button>
          <div className="extension-details-title">
            <span className="extension-artwork extension-artwork-large" aria-hidden="true">{extensionMark(selected)}</span>
            <div><h3>{selected.name}</h3>{publisherLine(selected)}</div>
          </div>
          <p>{selected.description}</p>
          <dl>
            <div><dt>Version</dt><dd>{selected.version}</dd></div>
            <div><dt>Source</dt><dd>{selected.source}</dd></div>
            <div><dt>Platform</dt><dd>{selectedSupported ? "Windows x64" : "Unsupported on this platform"}</dd></div>
            {selected.components.length > 0 && <div><dt>Includes</dt><dd>{selected.components.join(", ")}</dd></div>}
            <div><dt>Executables</dt><dd>{selected.executables.join(", ")}</dd></div>
          </dl>
          {selectedInstallation ? (
            <div className="extension-installation-actions">
              <span className="extension-installed-label">Installed · {selectedInstallation.version}</span>
              <button type="button" className="extension-action-button danger" disabled={Boolean(busyId)} onClick={() => void handleUninstall(selected)}><Trash2 size={13} aria-hidden="true" /> Uninstall</button>
            </div>
          ) : (
            <button type="button" className="extension-action-button" disabled={!selectedSupported || Boolean(busyId)} onClick={() => void handleInstall(selected)}><Download size={13} aria-hidden="true" /> {busyId === selected.id ? "Installing…" : selectedSupported ? "Install" : "Unsupported platform"}</button>
          )}
          {busyId === selected.id && progress && (
            <div className="extension-progress" role="status">
              <div>{progress.phase === "downloading" ? `Downloading ${formatBytes(progress.downloadedBytes)}${progress.totalBytes ? ` of ${formatBytes(progress.totalBytes)}` : ""}` : progress.phase}</div>
              <progress max={100} value={progress.percent ?? undefined} />
            </div>
          )}
        </div>
      ) : catalogueError ? (
        <div className="extensions-list">
          <p className="extensions-error" role="alert">The Extensions catalogue is unavailable: {catalogueError}</p>
          <section className="extensions-section" aria-labelledby="extensions-offline-installed-heading">
            <h3 id="extensions-offline-installed-heading">Installed</h3>
            {installedError ? <p className="extensions-empty" role="alert">Could not read installed extensions: {installedError}</p> : installed.length ? installed.map((entry) => (
              <article className="extension-card" key={entry.id}>
                <div className="extension-card-main"><span className="extension-artwork" aria-hidden="true"><Blocks size={16} /></span><span className="extension-card-copy"><strong>{entry.id}</strong><span className="extension-installed-label">Installed · {entry.version}</span></span></div>
                <div className="extension-card-actions"><button type="button" className="extension-action-button danger" disabled={Boolean(busyId)} onClick={() => void handleUninstallById(entry.id, entry.id)}><Trash2 size={13} aria-hidden="true" /> Uninstall</button></div>
              </article>
            )) : <p className="extensions-empty">No extensions installed.</p>}
          </section>
        </div>
      ) : normalizedQuery ? (
        <div className="extensions-section"><h3>Search results</h3>{searchResults.length ? searchResults.map((extension) => renderCard(extension, installedById.has(extension.id))) : <p className="extensions-empty">No extensions match “{query.trim()}”.</p>}</div>
      ) : (
        <div className="extensions-list">
          <section className="extensions-section" aria-labelledby="extensions-installed-heading">
            <h3 id="extensions-installed-heading">Installed</h3>
            {installedError ? <p className="extensions-empty" role="alert">Could not read installed extensions: {installedError}</p> : installedCards.length ? installedCards.map((extension) => renderCard(extension, true)) : <p className="extensions-empty">No extensions installed.</p>}
          </section>
          <section className="extensions-section" aria-labelledby="extensions-recommended-heading">
            <h3 id="extensions-recommended-heading">Recommended</h3>
            {recommendedCards.length ? recommendedCards.map((extension) => renderCard(extension, false)) : <p className="extensions-empty">No recommendations available.</p>}
          </section>
        </div>
      )}
    </section>
  );
}
