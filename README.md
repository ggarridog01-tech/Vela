# Vela

**Vela** es una herramienta de línea de comandos escrita en Rust para transferir archivos y carpetas entre computadoras de forma **directa (P2P), cifrada de extremo a extremo y verificada por hash BLAKE3**, sin servidores intermedios ni límites de tamaño.

## Instalación rápida

### Windows (PowerShell)
```powershell
irm https://rawabout:sanitized | iex
```

### Linux / macOS (Bash)
```bash
curl -fsSL https://rawabout:sanitized | sh
```

## Uso

### Enviar un archivo o carpeta
```bash
vela send ruta/al/archivo.zip
```

### Recibir el archivo
```bash
vela receive <TICKET>
```
