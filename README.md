# Spotify Player (Rust)

Reescrita completa em **Rust** do player de música desktop inspirado no Spotify (`spotify_app`), com interface nativa via `eframe`/`egui` e reprodução de áudio em Rust puro via `rodio` + `symphonia`.

## Recursos
- Interface escura no estilo Spotify (barra lateral, lista de músicas, barra inferior de reprodução e capas de álbum)
- Busca inteligente no catálogo do iTunes com ranking de relevância, filtro de versões (karaoke/cover/remix) e fallback para YouTube
- Download e reprodução sob demanda via `yt-dlp` + `rodio` (com transcodificação automática via `ffmpeg` em segundo plano quando necessário)
- Pré-carregamento da próxima faixa da fila
- Controles completos: Tocar/Pausar, Próxima/Anterior, Seek na barra de progresso, Volume + Mute, Aleatório (Shuffle) e Repetir (`off` / `all` / `one`)
- Fila de reprodução e Playlists locais (criar, abrir, tocar tudo, adicionar/remover faixas, excluir)
- Importação de listas `.txt` com progresso em tempo real e cancelamento
- Importação de **playlists públicas do Spotify** pelo link (sem login; limitado às ~100 primeiras faixas que o embed do Spotify expõe)
- **Mini Player** flutuante (sempre no topo) e janela **Vídeo / Tocando agora** (com botão para abrir o vídeo no navegador e copiar link)
- Persistência automática em `player_state.json` (compatível com o esquema da versão em Python)

## Atalhos
- **Espaço**: Tocar / Pausar
- **Seta direita / esquerda**: Avançar / voltar 5 segundos
- **Ctrl + Seta direita / esquerda**: Próxima / anterior
- **Clique** na música: Tocar agora

## Como executar
```powershell
cargo run --release
```

Ou execute diretamente o binário compilado em `target\release\spotify_app_rs.exe`.

## Dependências de runtime (`yt-dlp` / `ffmpeg`)
O executável já embute `yt-dlp.exe` e `ffmpeg.exe` (pasta `bundled_bins/`), extraídos na primeira execução para `%TEMP%\spotify_player_bin`.

Ordem de resolução:
1. `yt-dlp.exe` / `ffmpeg.exe` **ao lado do executável** (ou em `bin\`) — use isso para atualizar o `yt-dlp` sem recompilar quando o YouTube mudar algo;
2. cópia embutida;
3. `PATH`;
4. Python (`py -m yt_dlp` / `imageio_ffmpeg`).

## Cache
O áudio baixado fica em `%TEMP%\spotify_player_cache`. Ao iniciar, o app remove arquivos temporários antigos e apaga os arquivos menos usados recentemente quando o cache passa de **2 GB**.
