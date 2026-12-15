# Estado del proyecto

## Relevo del 15/12/2026: corrección de la auditoría

- **Situación:** alfa de diagnóstico. La aplicación analiza y prepara planes, pero las escrituras están desactivadas (feature `writes`) hasta una segunda auditoría independiente. No hay releases ni tags. El paquete declara 0.3.0, que no debe distribuirse.
- **Hecho:** F01 a F14 corregidos en Windows, un hallazgo nuevo en el desinstalador, mapa por grupo, galería de las diez identidades e icono de ventana. Estado, evidencia y commit de cada uno en el anexo de `AUDIT.md`.
- **Siguiente paso:** la lista «Pendiente, en orden» al final de `AUDIT.md`. Empieza por fusionar la PR de `feat/v0.1-alpha` y seguir desde una rama nueva creada en `main`.
- **Para retomar:** `npm ci`, `cargo test --workspace --locked`, `npm test`; `npm run demo` muestra la interfaz con datos sintéticos y `python scripts/release.py` genera el instalador sin rutas privadas.

Lo que sigue es el registro histórico, conservado como se escribió. Donde diga «sin repositorio» o «color pendiente», describe aquel momento.

# Estado inicial del proyecto

Última actualización del paquete: 15/12/2026.

- Diseño: dirección monocromática y navegación horizontal aprobadas; logotipo original, 50 iconos, 14 pantallas más catálogo. Corregidas dos asociaciones del mapa de Descargas. Elección definitiva de color pendiente. Última instrucción: sombras y 3D dentro de 2D; añadidas 14 variantes 2.5D y tokens CSS, sin cambiar marca, iconos ni datos. Candidatos archivados: 03, 11, 32; lima/carbono también gustó, no usar automáticamente.
- Producto: primera versión de escritorio gratuita y open source en GitHub. Rust como motor. Tauri 2/React/TypeScript/SQLite son arquitectura propuesta. Búsqueda, duplicados exactos, similares, organización, rastreador, historial y autorizaciones. Dominio fmyf.com como candidato futuro no verificado; IA/SEO/SEM fuera de V1.
- Preparación local verificada el 15/12/2026. La carpeta contenía únicamente el paquete de entrada. Se comprobaron los 195 archivos del manifiesto mediante SHA-256 y se cotejaron las 192 copias importadas antes de actualizar este registro. El proyecto sigue en fase de diseño, sin repositorio Git ni implementación.
- Pendientes de aprobación: licencia (Apache-2.0 propuesta), licencia/derechos de marca y assets, alias/correo noreply exacto, nombre remoto y cuenta GitHub, requisitos mínimos de SO, firma de código y política de publicación.

## Registro para continuar entre sesiones
Actualizar al terminar cada fase: fecha, responsable, fase, commit real (o pendiente), archivos modificados, pruebas/comandos y resultados, decisiones aprobadas, riesgos, próximos pasos. No añadir secretos, correos personales ni rutas de usuarios en documentación versionada.

## Verificación local del 15/12/2026

La revisión de preparación abarcó la importación de la guía, el material de diseño, las especificaciones y las reglas de exclusión. Git confirmó las exclusiones en una prueba aislada. El manifiesto de diseño coincide con los archivos locales. El registro semántico contiene 50 iconos con pares SVG/PNG. Se verificaron los cuatro pares de marca, las 14 pantallas y su catálogo, las 14 variantes de profundidad, los tokens CSS y los contenedores ICO e ICNS. En ambas versiones del mapa de detalle, las filas de Descargas y Descargas / Archivos usan las geometrías de sus iconos correspondientes.

Se detectaron Node.js, npm, Git, GitHub CLI, MSVC x64, Windows SDK y WebView2. Rust y Cargo quedan pendientes antes de compilar el motor. La compilación nativa y las pruebas de cada sistema corresponden a fases posteriores. El siguiente paso es acordar el entorno de compilación y documentar las decisiones de fase 0. La identidad Git requiere aprobación antes del primer commit, y la licencia del código y los derechos de los assets antes de distribuirlos.

## Fases 1 a 3 (15/12/2026): motor, operaciones seguras y aplicación de escritorio

- **Responsable:** mantenedor del proyecto (alias Git FMFF++10).
- **Decisiones aprobadas:**
  - Licencia Apache-2.0 para el código; la marca, los iconos y las maquetas quedan reservados (NOTICE).
  - Repositorio público `FMF-FindMyFile` con identidad noreply.
  - Rust y Tauri 2 (ADR 0001).
  - Prioridad de Descargas en la jerarquía de conservación.
  - Caché de borrado con máximos.
  - Organización por contexto con confirmación previa.
- **Versiones:**
  - 0.1.0: motor de solo lectura.
  - 0.2.0: planes de un solo uso, caché de borrado y movimientos sin sobrescritura.
  - 0.3.0: aplicación Tauri con la interfaz monocromática 2.5D aprobada.
  - Versión recomendada: 0.3.0 (Windows); el porqué está en CHANGELOG.md.
- **Commits (rama `feat/v0.1-alpha`):** desde la importación del sistema de diseño hasta las correcciones de las revisiones independientes; el detalle está en `git log`.
- **Pruebas:**
  - 43 tests de Rust en 3 ejecuciones y 6 tests de frontend.
  - clippy sin avisos.
  - Build NSIS de Windows.
  - Smoke test del `.exe` por su IPC real.
  - Revisión visual frente a las maquetas y benchmark medido.
  - cargo audit, cargo deny, npm audit y gitleaks limpios.
  - Evidencia en CHANGELOG.md y docs/AUDIT.md.
- **Decisiones técnicas registradas:** docs/adr/0001 a 0005.
- **Riesgos abiertos:**
  - Sin pruebas en macOS ni Linux.
  - Instaladores sin firmar.
  - `execute_plan` bloquea el estado mientras se ejecuta.
  - El historial no se rota.
  - El detalle está en docs/AUDIT.md.
- **Siguiente fase:** Chromatic Engine (identidades cromáticas), sobre la base monocromática aprobada. El motor Rust de duplicados y sus mecanismos de seguridad no se modifican.
