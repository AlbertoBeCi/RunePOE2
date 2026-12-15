# RunePolle — Overlay de precios para Expedition (PoE 2)

Repositorio oficial: https://github.com/AlbertoBeCi/RunePOE2

Programa nativo en **Rust** para Windows que analiza la pantalla buscando la ventana de **Runeshape Combinations** (Expedition) de *Path of Exile 2* y muestra los precios de `poe.ninja` superpuestos justo al lado de cada fila, con caché local actualizada cada **2 horas** y **auto-updater integrado** vía GitHub Releases.

## Requisitos
- Windows 10 / 11 (usa **Windows OCR** nativo y Win32 GDI; no requiere instalar Tesseract ni dependencias externas).
- *Path of Exile 2* en modo **Ventana sin bordes (Windowed Fullscreen)** para que el overlay pueda dibujarse encima del juego.

## Uso rápido
```powershell
.\target\release\runepolle.exe
```

### Atajos globales
- **`F7`**: Analiza la pantalla una sola vez y deja los precios **fijos** hasta que hagas clic en cualquier sitio o pulses `Esc` (en espera consume ~0% de CPU).
- **`F9`**: Fuerza la actualización de precios desde `poe.ninja` en ese momento.
- **`F10`**: Comprueba y descarga automáticamente actualizaciones desde GitHub.
- **`Ctrl + Shift + Q`**: Cierra el programa.

### Comandos útiles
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
- **Auto-update**: Al abrir `runepolle.exe`, comprueba si hay una versión más nueva en `AlbertoBeCi/RunePOE2`, descarga el nuevo `.exe` y se reinicia automáticamente (también puedes ejecutar `runepolle.exe --check-update`).
- **Publicar una nueva versión**: sube `version` en `Cargo.toml`, haz commit y crea un tag `git tag v0.2.0 && git push --tags`; GitHub Actions compilará y publicará la release automáticamente.
