# CI e release di AstroT

Questa cartella contiene la CI locale e i sei comandi di build nativi. I workflow GitHub usano gli stessi script Python e gli stessi comandi di Cargo. Leggere anche i limiti indicati sotto: un computer non può verificare gli altri sistemi operativi.

## Prima del commit

Dalla radice del repository:

```bash
python3 dev/automation/ci.py
```

Su Windows:

```powershell
python dev\automation\ci.py
```

Lo script verifica o installa rustup se manca, aggiorna il canale Rust `stable`, installa rustfmt, Clippy e il target nativo, e usa sempre `cargo +stable`. L'installer ufficiale di rustup viene scaricato via HTTPS e verificato con il checksum pubblicato da Rust. L'installazione non modifica automaticamente il PATH della shell: lo script aggiunge la cartella Cargo al PATH della propria esecuzione.

Le verifiche comprendono unit test degli strumenti di automazione, Prettier, traduzioni, rustfmt, controlli `xtask`, Clippy con `-D warnings`, tutti i test del workspace, build di sviluppo, build `--release`, avvio della CLI e preparazione del runtime Python nativo. Su Linux viene inoltre costruito, estratto ed eseguito un archivio portabile di prova, con binari `dist`, runtime Python e bridge. Gli smoke dei bridge usano un modello ONNX sintetico su CPU; non verificano modelli reali o GPU. I controlli indipendenti continuano anche dopo un errore; quelli senza prerequisiti vengono segnati come `SKIP`. Il risultato finale è negativo se anche un solo controllo richiesto fallisce o è saltato. Cargo non può eseguire test che non compilano: `--no-fail-fast` prosegue tra i test compilati, non elimina questo limite.

Occorrono Git, Python 3.10 o successivo (consigliato 3.14 aggiornato), Node.js e Prettier 3.10.2. GitHub usa Node 24 e Python 3.14 aggiornato nei job ordinari; il container Debian 11 conserva il suo Python di sistema 3.9. Installare Prettier prima del controllo:

```bash
npm install --global --ignore-scripts prettier@3.10.2
```

Servono anche gli strumenti di compilazione nativi, spazio su disco e accesso alla rete. Per FFTW il numero di compilazioni parallele segue `CARGO_BUILD_JOBS` (due per impostazione predefinita) oppure il valore intero positivo `ASTROT_FFTW_BUILD_JOBS`, se impostato. La prima esecuzione può richiedere molto tempo: scarica le dipendenze Rust, i dati verificati, un runtime Python e i suoi pacchetti. La cartella dei dati predefinita è `~/.cache/astrot-automation/data`, separata dal sorgente. Si può cambiare con `ASTROT_AUTOMATION_DATA_DIR`. Gli script impostano `ASTROT_DATA_DIR` per i test sui cataloghi e non avviano quei test se la verifica dei dati fallisce.

Il log riporta sistema, architettura, SHA del commit se disponibile, eventuali modifiche locali, checksum di `Cargo.lock` e principali impostazioni Cargo. La verifica locale avviene sul contenuto effettivo della directory, incluse modifiche non ancora committate. Variabili Cargo, tool installati e SDK locali possono rendere l'ambiente diverso da GitHub.

## I sei script di release

Ogni comando richiede il sistema e l'architettura indicati. Non simula build di altri sistemi e rifiuta un'architettura diversa anche se la macchina potrebbe usare emulazione; su Windows serve anche un interprete Python dell'architettura nativa e su macOS non è supportato l'avvio di Python tramite Rosetta. Il compilatore Rust deve avere l'host corrispondente al target nativo; un rustup installato per un'architettura emulata va reinstallato per quella effettiva. Le release GitHub usano il medesimo `build_release.py` con il target corrispondente.

| Sistema e processore | Comando                                            |
| -------------------- | -------------------------------------------------- |
| Windows x86_64       | `dev\automation\build-windows-x86_64.bat`          |
| Windows ARM64        | `dev\automation\build-windows-arm64.bat`           |
| Linux x86_64         | `bash dev/automation/build-linux-x86_64.sh`        |
| Linux ARM64          | `bash dev/automation/build-linux-aarch64.sh`       |
| macOS Intel          | `bash dev/automation/build-macos-intel.sh`         |
| macOS Apple Silicon  | `bash dev/automation/build-macos-apple-silicon.sh` |

Ogni script aggiorna Rust stable e il target nativo, verifica i dati di `data.lock`, esegue i test, compila i binari con il profilo `dist`, ne controlla la compatibilità, prepara e verifica il runtime Python e FFTW e costruisce i pacchetti previsti. Dopo la preparazione di FFTW vengono eseguiti anche i test del relativo crate con la libreria inclusa, compreso quello normalmente ignorato. I test, la build e i preparativi indipendenti sono tentati anche in presenza di altri errori. I pacchetti dipendenti da un prerequisito non riuscito vengono segnati come saltati e il risultato finale è negativo. I file dello stesso target e della stessa versione prodotti da un'esecuzione precedente vengono eliminati prima di iniziare, per non scambiare un vecchio pacchetto per uno nuovo.

I pacchetti sono in `dist/`, con un checksum per target. Windows produce l'installer; macOS il DMG; Linux AppImage e pacchetto Debian. Sui computer locali gli script non installano silenziosamente l'applicazione: la prova dell'installer Windows e dell'installazione Debian viene eseguita solo sui runner GitHub temporanei. Il DMG viene montato, verificato ed eseguito anche in locale; l'AppImage viene avviata con `--version`, poi estratta per verificare runtime e bridge.

Questi smoke confrontano anche i file di `docs/licenses` nel pacchetto estratto o installato con quelli del sorgente. Per l'installer Windows e il pacchetto Debian il confronto avviene durante la prova di installazione su GitHub; non sostituisce la verifica delle altre licenze distribuite con le dipendenze.

### Prerequisiti di piattaforma

- **Windows:** Visual Studio Build Tools con C++ e Windows SDK; per ARM64 anche gli strumenti MSVC ARM64 e Clang. Servono il .NET SDK (lo script di build installa da sé il WiX Toolset 5), Python nativo e Pillow 13.0.0. GitHub usa Python 3.14. Il tool controlla gli import diretti dei binari e rifiuta variabili d'ambiente che sovrascrivono i flag CRT in `.cargo/config.toml`. In questa versione non viene applicata una firma Authenticode agli installer.
- **macOS:** obiettivo macOS 14 o successivo, su Intel e Apple Silicon. Servono Xcode Command Line Tools, Python nativo, Pillow 13.0.0 e `create-dmg` (`brew install create-dmg`). GitHub usa Python 3.14. I controlli verificano architettura e versione minima effettiva dei file Mach-O dell'applicazione, del runtime Python e delle librerie FFTW; rimane necessario provarli su macOS 14. Senza `CODESIGN_IDENTITY` la firma è ad hoc; senza `NOTARIZE_PROFILE` il DMG non è notarizzato e Gatekeeper può mostrarne il blocco. Configurare le credenziali Apple separatamente per una distribuzione pubblica.
- **Linux:** compilatore C/C++, `pkg-config`, librerie di sviluppo Wayland e XKB, Python, Pillow, `dpkg-deb`, `file`, `binutils`, `patchelf`, `curl` e `appimagetool` per l'architettura nativa. Su Debian/Ubuntu: `sudo apt-get install build-essential pkg-config libxkbcommon-dev libwayland-dev python3 python3-pip file dpkg-dev binutils patchelf curl`. `patchelf` rimuove i percorsi di build dalle librerie FFTW e imposta il percorso relativo `$ORIGIN`. Servono entrambi gli strumenti AppImage e Debian. Il runtime tipo 2 incorporato nell’AppImage è una copia verificata con SHA-256 conservata nel repository. GitHub compila le release nel container Debian 11, con glibc 2.31, e usa un Python bootstrap verificato per gli strumenti di packaging; su una distribuzione più recente il controllo glibc può fallire anche se il programma funziona su quel computer. Per riprodurre la compatibilità GitHub usare Debian 11 o un container Linux della stessa architettura.

Su Windows e macOS si possono installare gli strumenti Python con le stesse versioni e gli stessi hash della release:

```bash
python -m pip --isolated install --disable-pip-version-check --no-cache-dir --force-reinstall --no-deps --only-binary=:all: --require-hashes -r packaging/python/tools-requirements.txt
```

## Dipendenze e dati

Le dipendenze Cargo restano quelle di `Cargo.lock`: i comandi usano `--locked` e non eseguono `cargo update`. Aggiornare il compilatore non aggiorna le dipendenze. Il runtime dei bridge usa CPython 3.13.18 da python-build-standalone, con un archivio e SHA-256 fissati per ciascuno dei sei target. Le dipendenze Python dirette e transitive sono fissate con hash in `packaging/python/requirements.txt`; i due pacchetti compilati localmente per Windows ARM64 usano sorgenti e strumenti di build fissati separatamente. I modelli IA restano esterni, come in precedenza.

Su Linux ARM64 il Python incluso imposta per prudenza `OPENBLAS_CORETYPE=ARMV8` se la variabile non è già stata scelta dall'utente: una prova emulata ha rilevato risultati errati nel percorso ARMv9 SME di OpenBLAS. La scelta può ridurre le prestazioni; un'impostazione esplicita viene rispettata, ma potrebbe riattivare il percorso non ancora verificato. Occorrono prove numeriche su hardware SVE/SME nativo prima di eliminare questa precauzione.

I tre file `.in` e i rispettivi `.txt` sono mantenuti con `uv` 0.13.7. Per rigenerare gli stessi lock dalla radice, impostare la data di esclusione usata e lanciare:

```bash
export UV_EXCLUDE_NEWER=2026-12-02T23:00:00Z
for name in requirements build-requirements tools-requirements; do
  uv pip compile --universal --python-version 3.13 --generate-hashes \
    -o "packaging/python/${name}.txt" "packaging/python/${name}.in"
done
# Ripristina nel lock le attribuzioni originali: uv non copia le intestazioni dei file .in.
python3 - <<'PY'
from pathlib import Path
source = Path('packaging/python/requirements.in').read_text(encoding='utf-8')
header, separator, _ = source.partition('# The AI runtime ships')
if not separator or 'Copyright (C) 2026 Fabio Tempera (Ft2801)' not in header:
    raise SystemExit('Intestazione originale non trovata: non riscrivo il lock')
lock = Path('packaging/python/requirements.txt')
lock.write_text(header + lock.read_text(encoding='utf-8'), encoding='utf-8')
PY
```

Per un aggiornamento intenzionale scegliere una nuova data e ricontrollare le wheel e i test sulle piattaforme. Non esiste alcun aggiornamento automatico delle dipendenze: ogni bump è un commit rivisto da una persona, con i lock rigenerati e la suite rilanciata.

I cataloghi sono scaricati e confrontati con i checksum già presenti in `data.lock`; il lockfile non viene modificato. Se il servizio VizieR principale non risponde, lo script prova il mirror CfA e accetta il risultato solo se il checksum coincide. Il catalogo `pgc_bright` viene convertito a CRLF solo se quella rappresentazione coincide con il checksum già registrato. Un dato non disponibile o non corrispondente fa fallire il gate, non viene ignorato. Le connessioni HTTP inattive e i fetch Git hanno un timeout predefinito di 180 secondi; per reti lente si può impostare `ASTROT_DATA_TIMEOUT_SECONDS` tra 1 e 3600. Il limite HTTP riguarda le operazioni sul socket, non la durata totale di uno scaricamento attivo.

## Versione unica

La versione del progetto vive in un solo posto, `[workspace.package]` del `Cargo.toml` radice: i
crate la ereditano, i binari la incorporano con `env!("CARGO_PKG_VERSION")`, `make_assets.py` la
stampa negli installer e l'automazione la legge con `workspace_version()`. Per portarla a una nuova
versione, con tutti i documenti che la citano (comandi di esempio e nomi dei pacchetti):

```bash
python3 dev/scripts/set_version.py 1.1.0            # scrive la versione ovunque
python3 dev/scripts/set_version.py 1.1.0 --dry-run  # mostra solo le modifiche
python3 dev/scripts/set_version.py --check          # fallisce se un documento è rimasto indietro
```

Le versioni che non sono quelle della suite (i modelli delle reti AI in `docs/models.md` e
`ATTRIBUTION.md`, le fixture dei test, le versioni delle librerie) non vengono toccate.

## Il riepilogo unico della CI

Ogni job scrive `ci-report/<job>.txt` con il risultato di ogni suo controllo e le righe di errore di
quelli falliti (`Report.write_errors` in `common.py`). La final gate di CI e quella della release
chiamano `dev/automation/summary.py`, che unisce quei file in **un solo documento**: una sezione per
ogni fase della pipeline e, dentro, una sottosezione per ogni sistema operativo, con il dettaglio
vero di ogni controllo fallito, non una tabella generica. Il file unico è `AstroT-CI-summary.txt` (o
`AstroT-release-summary.txt`): contiene il riepilogo e, in coda, l'output completo di ogni job. Finisce
in un solo artefatto della run (gli artefatti intermedi `ci-report-*` vengono rimossi), oltre che nel
riepilogo del passo su GitHub.

## GitHub: da main alla release

1. Ogni push a `main` avvia la CI. Non sono previsti trigger per pull request, altri branch o esecuzione manuale.
2. La CI verifica Linux, Windows e macOS e compila sei target nativi. I job e le varianti indipendenti non si cancellano al primo errore; il gate finale richiede il successo di tutti.
3. Un evento `workflow_run` viene generato anche quando la CI fallisce, ma i job di build della release partono solo se la CI è riuscita per un push di `main`. Tutti i checkout della release usano esattamente lo SHA di quella CI, non il valore predefinito del nuovo workflow.
4. Le sei build e i loro controlli proseguono indipendentemente. Solo dopo il gate di tutte le piattaforme vengono scaricati e verificati gli 8 pacchetti e i checksum. Viene pubblicata una release GitHub stabile `vX.Y.Z` con gli 8 pacchetti e `SHA256SUMS.txt`.
5. Se la stessa versione esiste già, come concordato per l'attuale fase privata, la release viene temporaneamente riportata a bozza, il tag viene spostato sul commit verificato, i vecchi asset vengono sostituiti e la release viene ripubblicata solo dopo la verifica degli asset. I caricamenti usano l'ID della bozza e il suo endpoint GitHub verificato, senza dipendere dalla ricerca per tag. L'operazione non è atomica: durante la sostituzione la release non è disponibile. Se un caricamento o un altro passo fallisce, la bozza può restare incompleta; controllare il log e rieseguire il workflow. Una bozza non riconoscibile o più bozze per la stessa versione bloccano la pubblicazione e richiedono un controllo manuale. Gli artifact della build sono conservati per 30 giorni secondo la configurazione GitHub.

Le pubblicazioni sono serializzate. GitHub consente fino a 100 job in attesa e non garantisce l'ordine dei push; se un commit più recente è già stato pubblicato, una build precedente non può sovrascriverlo. Anche un force-push che rimuove il commit verificato da `main` blocca la pubblicazione. In tali casi il relativo job di pubblicazione fallisce esplicitamente invece di pubblicare una versione superata.

La sostituzione richiede release **non immutabili** e permessi GitHub `contents: write` nel solo job di pubblicazione. Una release già resa immutabile da GitHub non può essere sostituita né il suo tag riutilizzato, anche se viene eliminata. Verificare le impostazioni del repository e gli eventuali ruleset sui tag. Il branch predefinito deve essere `main`, con entrambi i workflow presenti, e Actions e i runner necessari devono essere abilitati. GitHub non avvia normalmente un workflow `push` per modifiche effettuate da un altro workflow usando il suo `GITHUB_TOKEN`; eventuali indicazioni di skip della CI nei commit sono anch'esse gestite da GitHub. I runner per repository privati consumano minuti e possono generare costi.

L'updater attuale confronta i numeri di versione: sostituire una `1.0.0` con un'altra `1.0.0` **non** viene rilevato come aggiornamento. Inoltre, finché il repository è privato, l'updater attuale usa l'API GitHub senza credenziali e non può leggere la release privata. Questo comportamento non viene modificato dagli script. Prima della distribuzione pubblica è consigliabile passare a versioni crescenti e release immutabili.

Ogni job della CI e della release scrive gli errori dei suoi controlli in un file di testo (l'esito di ogni controllo, poi le righe di errore di ogni passo fallito, senza colori). Il gate finale li unisce in un unico artefatto con `dev/automation/summary.py`: `AstroT-CI-summary.txt` per la CI e `AstroT-release-summary.txt` per la release, una sezione per ogni fase e una sottosezione per ogni sistema operativo, accanto al dettaglio completo dei job (`-details.txt`). In locale `ci.py` e `build_release.py` scrivono gli stessi report per job in `target/ci-report/`.

Rust segue sempre l'ultima stable, sia su GitHub sia in locale: `ci.py` e `build_release.py` eseguono `rustup update stable`, e `cargo xtask` lo fa da solo una volta al giorno (`ASTROT_NO_RUST_UPDATE=1` lo salta). Una toolchain locale più vecchia di quella dei runner non vede i nuovi lint di Clippy: è successo con 1.99 in locale contro 1.100 su GitHub. Anche Prettier va installato alla versione fissata (`npm install --global prettier@3.10.2`), altrimenti il suo controllo locale non parte.

Le versioni dei runner, degli SDK e di Rust stable possono cambiare tra un'esecuzione locale e una su GitHub. Solo GitHub può verificare realmente i sei ambienti remoti: una CI locale verde non garantisce da sola una release GitHub verde.
