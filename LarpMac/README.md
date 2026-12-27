# LarpMac

Um shell gráfico estilo macOS para Windows, escrito em Rust nativo:
barra de menus superior, Dock com magnificação, Mission Control/Spaces,
Spotlight, Launchpad, Central de Notificações, barras de título estilo
Mac (sinaleiros de fechar/minimizar/maximizar) e 18 aplicativos próprios
— tudo com vidro fosco estilo "Liquid Glass" desenhado em Direct2D.

O LarpMac roda **por cima do Explorer** (não o substitui na instalação
padrão) e só toca em `HKCU`: pode esconder/mostrar a barra de tarefas e
os ícones da área de trabalho, definir o Finder como explorador padrão
e redirecionar `ms-settings:` — sempre com backup reversível, para a
desinstalação deixar o Windows exatamente como estava. Nada pede
administrador.

## Compilar

Requisitos: Windows 10/11 x64, Windows SDK, Visual Studio Build Tools
(linker MSVC) e Rust com o target MSVC:

```powershell
rustup target add x86_64-pc-windows-msvc
./build-rust.ps1            # compila (release) e monta dist\LarpMac\
./build-rust.ps1 -SomenteCompilar
```

Ou simplesmente faça push para o GitHub: o workflow
`.github/workflows/build.yml` compila no `windows-latest` e publica o
pacote `dist/LarpMac` como artefato de cada execução.

Os binários vão para `target\release\` (ou `$env:CARGO_TARGET_DIR`).
Pacote mínimo para instalar: os `LarpMac*.exe`/`LarpMac*.dll` gerados +
a pasta `instalador\` (o `build-rust.ps1` já monta isso em `dist\LarpMac\`).

## Instalar

Na pasta do pacote:

1. Rode `LarpMacSetup.exe` (assistente com os quatro modos), **ou**
2. Use os scripts no PowerShell:
   `powershell -ExecutionPolicy Bypass -File .\instalar.ps1 -Modo completo`

Modos de instalação (`modo.txt`):

| Modo | Conteúdo |
|---|---|
| `completo` | shell (substitui o Explorer) + barras de título + aplicativos |
| `apps` | Finder + os 18 apps |
| `titulos` | shell + barras de título (sem trocar o shell) |
| `apps_titulos` | aplicativos + barras de título (sem trocar o shell) |

Destino: `%LOCALAPPDATA%\Programs\LarpMac` (por usuário, sem admin).
Dados e backups de registro: `%LOCALAPPDATA%\LarpMac\ajustes.txt`.

### Desinstalar

`LarpMacSetup.exe --desinstalar` (ou `instalador\desinstalar.ps1`):
restaura o registro a partir dos backups, reexibe a barra de tarefas
original e remove a pasta de instalação.

## Arquitetura

Workspace Cargo com 8 crates:

- **`larpmac-comum`** — biblioteca compartilhada: nomes/constantes,
  temas (Sequoia, Tahoe, Golden Gate, Leopard, System 1, claro/escuro),
  ajustes em `ajustes.txt`, matemática do vidro (squircle, molas) e a
  camada Win32 (DWM backdrop, registro, DirectWrite, ícones, captura
  GDI do fundo, HTTP, processos, pintura Direct2D e o runtime de janelas).
- **`larpmac-shell`** (`LarpMacShell.exe`) — o próprio shell: barra de
  menus, Dock, painéis (Spotlight/Launchpad/Notificações/Área de
  transferência/Alt+Tab), Mission Control + Spaces, atalhos globais,
  relógio/bateria/volume na barra de menus, ocultar o chrome do
  Explorer e ganchos de título/teclado.
- **`larpmac-finder`** (`LarpMacFinder.exe`) — o Finder: barra lateral,
  abas, histórico, 4 visualizações, busca, lixeira real do shell,
  renomear, ZIP (writer + inflate próprios, sem crates externas),
  Quick Look, informações, arrastar-e-soltar; também resolve diálogos
  de abrir/salvar (`--escolher`) e aceita navegação via `WM_COPYDATA`
  da instância reserva oculta.
- **`larpmac-janelas`** (`LarpMacWindow.dll`) — subclassing das barras
  de título: área não-cliente redesenhada em GDI com sinaleiros
  funcionais (fechar/minimizar/maximizar) e título em fonte Segoe UI.
- **`larpmac-gancho`** (`LarpMacGancho.dll`) — carregador injetado via
  `WH_GETMESSAGE` que troca a DLL de título real em tempo de execução
  (mapa compartilhado `Local\LarpMacGanchoMapa1`, com geração).
- **`larpmac-ajustes`** (`LarpMacSettings.exe`) — Ajustes do Sistema:
  temas, controles do Liquid Glass, toggles de registro, restaurar.
- **`larpmac-setup`** (`LarpMacSetup.exe`) — instalador dos 4 modos,
  atalhos, backups de registro e desinstalação exata.
- **`larpmac-apps`** — 18 binários: Calculadora, Notas, Terminal,
  Monitor de Atividade, Relógio, Calendário, Clima, Fotos, Pré-visualizar,
  TextEdit, Música, Lembretes, Contatos, App Store, Forçar Encerrar,
  Captura, Mapas (tiles OSM) e Safari (WebView2 via COM manual).

O vidro real ("Liquid Glass") captura os pixels atrás de cada painel
(GDI), aplica blur + vibração + lente e brilho especular que segue o
ponteiro (mola com 0,3s); sem captura, usa o backdrop fosco do DWM
como fallback.

## Notas de verificação

- O código do workspace foi verificado com
  `cargo check --target x86_64-pc-windows-msvc` (todos os crates) e os
  testes puros passam (`cargo test -p larpmac-comum`, 10 testes; ZIP do
  Finder, 2 testes). Os poucos pontos que usam a feature
  `Foundation_Numerics` (criação de pincéis Direct2D e `SetTransform`)
  foram conferidos contra as assinaturas do crate `windows` 0.58.
  A primeira compilação/linkagem completa acontece na sua máquina
  (ou no GitHub Actions) — ver "Compilar".
- Alguns recursos Win32 gated por features pesadas do crate `windows`
  (ex.: `CreateMutexW`, leitura/escrita de arquivos de pipe) são
  chamados via FFI direta (`kernel32`) para manter o conjunto de
  features enxuto; o comportamento é o mesmo.

Veja `instalador/LEIA.txt` para o resumo do instalador.
