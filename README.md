<p align="center">
  <img src="assets/banner.jpg" alt="RunePOE2 — Path of Exile 2 Expedition Price Overlay" width="100%">
</p>

<p align="center">
  <a href="https://github.com/AlbertoBeCi/RunePOE2/releases/latest">
    <img src="https://img.shields.io/github/v/release/AlbertoBeCi/RunePOE2?style=for-the-badge&color=d4af37&labelColor=101218" alt="Latest Release">
  </a>
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&labelColor=101218" alt="Windows 10/11">
  <img src="https://img.shields.io/badge/Rust-Native-dea584?style=for-the-badge&labelColor=101218" alt="Rust">
</p>

---

Programa nativo en **Rust** para Windows con **interfaz gráfica oscura**, icono propio, análisis en directo de **Runeshape Combinations** (Expedition) y **Templo de Alva / Atziri** (ruta más rápida sobre el tablero 9×9), guía de **Rumores de Expedition (1.0)**, caché de `poe.ninja` cada **2 horas** y **auto-updater integrado** vía GitHub Releases.

## Requisitos
- Windows 10 / 11 (usa **Windows OCR** nativo y Win32 GDI; no requiere instalar Tesseract ni dependencias externas).
- *Path of Exile 2* en modo **Ventana sin bordes (Windowed Fullscreen)** para que el overlay pueda dibujarse encima del juego.

## Uso rápido
Descarga `runepolle.exe` desde la [última release](https://github.com/AlbertoBeCi/RunePOE2/releases/latest) y ejecútalo directamente (no necesita instalación ni otras carpetas).

### Botones y atajos globales
- **`F7` (`Escanear`)**: Analiza la pantalla una sola vez y deja los precios **fijos** hasta que hagas clic en cualquier sitio o pulses `Esc` (en espera consume ~0% de CPU).
- **`F9` (`Precios`)**: Fuerza la actualización de precios desde `poe.ninja` en ese momento.
- **`F10` (`Update`)**: Comprueba y descarga automáticamente actualizaciones desde GitHub.
- **`Rumores`**: Muestra en la interfaz los 20 rumores de Expedition (*Uncharted Waters*) de PoE 2 `1.0` ordenados de mejor (`S+`) a peor (`C`) con scroll con la rueda del ratón.
- **`Teclas`**: Permite cambiar las teclas globales (`F7`, `F9`, `F10`) al instante y guardarlas en `config.json` (o restaurarlas por defecto).
- **`Ctrl + Shift + Q`**: Cierra el programa.

### Comandos útiles (opcional desde terminal)
- Actualizar solo el archivo de precios (`prices_cache.json`):
  ```powershell
  .\target\release\runepolle.exe --refresh-only
  ```
- Probar la detección OCR y precios sobre una imagen local:
  ```powershell
  .\target\release\runepolle.exe --test-image ruta\a\captura.jpg
  ```

## Archivos generados y actualizaciones
- **`prices_cache.json`**: Guarda **188 ítems** exclusivos de *Runeshape Combinations* con precio en `poe.ninja` (Currency, Runes, Verisium/Alloys, Expedition, UncutGems y Ritual/Sagas) con su valor en Divine, Exalted y Chaos. Se actualiza automáticamente cada 2 horas (`7200` s).
- **`config.json`**: Configuración editable (`league`, `refresh_interval_secs`, `primary_currency`, `overlay_offset_x`, `overlay_alpha`, `debug_ocr`, `auto_update`, `update_repo`).
- **Auto-update**: Al abrir `runepolle.exe`, comprueba si hay una versión más nueva en `AlbertoBeCi/RunePOE2`, descarga el nuevo `.exe` y se reinicia automáticamente (también puedes usar `F10` o `runepolle.exe --check-update`).
- **Publicar una nueva versión**: sube `version` en `Cargo.toml`, haz commit y crea un tag `git tag v0.2.2 && git push --tags`; GitHub Actions compilará y publicará la release automáticamente.
