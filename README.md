# LRC-Kara

**LRC-Kara** é um estúdio desktop nativo em **Rust + GPUI** (com modo **CLI headless** no mesmo binário) para gerar overlays de karaokê transparentes de alta qualidade (`WebM VP9 Alpha` e `MOV ProRes 4444 Alpha`) a partir de arquivos `.lrc`.

## Recursos

- **Renderizador 100% Rust puro (`cosmic-text` + `swash` + `tiny-skia` + `rayon`):** o mesmo motor com *2× supersampling*, contornos vetoriais arredondados, gradiente de 3 paradas, sombra e *glow* em alfa pré-multiplicado alimenta tanto o preview WYSIWYG em tempo real no GPUI quanto a exportação final multithread.
- **Entrada LRC híbrida:**
  - 1 arquivo `.lrc` bilíngue (duas linhas no mesmo timestamp, ou separador ` || ` / ` | `);
  - 2 arquivos `.lrc` separados (`--lrc` + `--trans`);
  - 1 arquivo `.lrc` simples (sem tradução, centralizado automaticamente);
  - Suporte a **Enhanced LRC** (`<mm:ss.xx>` por palavra/sílaba) e tags `[ti:]`, `[ar:]`, `[al:]`, `[length:]`, `[offset:]`.
- **Sincronismo em camadas:**
  - **Auto:** Enhanced LRC → Análise vocal *mid-side* (FFT 400–2800 Hz via `rustfft`) do áudio carregado → Linear.
  - Detecção automática de pausas instrumentais longas com contagem de entrada em 3 pontos (`• • •`).
- **Interface GPUI interativa:**
  - Lista clicável de linhas + editor inline de texto e timestamps + exportação do `.lrc` editado.
  - Preview WYSIWYG ao vivo sobre 5 fundos (`Dark`, `Light`, `Black`, `White`, `Green`), canvas redimensionável (**Horizontal `850×120`**, **Vertical Mobile `480×850`** e **Custom** com inputs `W × H` e alças arrastáveis com o mouse + tipografia responsiva multi-linha com varredura sequencial), reprodução sincronizada com áudio (`rodio`), scrubber da linha (0–100%) e linha do tempo completa.
  - Inspetor de 5 abas: **Paleta & FX** (6 presets + cores customizadas + glow/contorno/sombra), **Tipografia & Layout** (fontes do sistema, tamanhos, pesos, posições Y, resolução), **Sync & FX** (suavização da varredura, linha divisória, cartão de abertura, offset global, modo de sync e peso vocal), **Buscar/IA** (busca online em LRCLIB/NetEase/KuGou com campo editável pré-preenchido via tags de áudio + IA local GGUF sob demanda `Qwen3.5-4B` / `Qwen3.5-2B` / `Gemma-4-E2B` em processo efêmero Vulkan que libera 100% da VRAM/RAM ao concluir) e **Exportar** (WebM VP9 / MOV ProRes 4444, 30/60 fps, CRF, áudio opcional, presets JSON).

## Requisitos de runtime e armazenamento

- **Linux:** Wayland ou X11 + Vulkan (AppImage portátil). Dados, modelos GGUF, runtime Vulkan e presets ficam em `~/.local/share/lrc-kara/`.
- **Windows:** Executável único portátil (`LRC-Kara-*-windows-x64-portable.exe`). Modelos GGUF, runtime Vulkan (`llama-server.exe`) e presets ficam em `%LOCALAPPDATA%\LRC-Kara\`.
- **`ffmpeg`:** instalado no `PATH` do sistema para exportação de vídeo (não é embutido para manter os pacotes leves).

## Uso via CLI

```bash
# Abrir interface gráfica (opcionalmente pré-carregando arquivos)
lrc-kara --lrc musica.lrc --audio musica.flac

# Renderização headless em lote
lrc-kara render \
  --lrc musica.lrc \
  --audio musica.flac \
  --palette gin-iro \
  --width 850 --height 120 --fps 60 --crf 18 \
  --out "Musica - Karaoke.webm"

# Buscar letras sincronizadas online (LRCLIB + NetEase + KuGou)
lrc-kara search "万事屋ブルース"

# Processar romaji cantável + tradução com IA local GGUF (one-shot Vulkan, libera VRAM)
lrc-kara ai-process --lrc musica.lrc --model qwen35-4b --task romaji-and-translate --lang pt-br

# Gerar apenas 1 quadro PNG transparente de prévia
lrc-kara render --lrc musica.lrc --audio musica.flac --preview-png preview.png --preview-time 6.2
```

## Build local

```bash
cargo build --release
```
