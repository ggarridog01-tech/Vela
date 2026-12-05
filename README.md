# Vela

**Vela** es una herramienta de línea de comandos escrita en Rust para transferir archivos y carpetas entre computadoras de forma **directa (P2P), cifrada de extremo a extremo y verificada por hash BLAKE3**, conservando el nombre original de tus archivos sin servidores intermedios ni límites de tamaño.

---

## Características principales

* **Conexión directa P2P:** Establece túneles QUIC directos entre el emisor y el receptor atravesando NAT automáticamente.
* **Cifrado de extremo a extremo:** Todo el tráfico viaja cifrado mediante TLS 1.3 con verificación de identidad por llave pública.
* **Integridad garantizada:** Cada bloque transferido se valida automáticamente mediante hashes criptográficos BLAKE3.
* **Nombres originales intactos:** Conserva automáticamente el nombre real del archivo o carpeta al recibirlo.
* **Sin instalación compleja:** Binario único sin dependencias externas ni permisos de administrador.

---

## Instalación rápida

### Windows (PowerShell)
Ejecuta este comando en PowerShell (no requiere permisos de administrador):

```powershell
irm https://raw.githubusercontent.com/ggarridog01-tech/Vela/main/install.ps1 | iex
```

### Linux / macOS (Bash)
```bash
curl -fsSL https://raw.githubusercontent.com/ggarridog01-tech/Vela/main/install.sh | sh
```

---

## Uso

### 1. Enviar un archivo o carpeta
En la computadora de origen, ejecuta:

```bash
vela send ruta/al/archivo.zip
```

Vela indexará el archivo y mostrará un comando listo para copiar con un ticket único de conexión.

### 2. Recibir el archivo
En la computadora de destino, pega el comando generado por el emisor:

```bash
vela receive <TICKET>
```

Por defecto, el archivo se guardará en la carpeta actual con su nombre original. Puedes especificar otra carpeta de destino con -o:

```bash
vela receive <TICKET> -o ./descargas
```