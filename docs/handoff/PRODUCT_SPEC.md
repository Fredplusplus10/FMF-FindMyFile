# FindMyFile (FMF) — contrato de implementación

Este contrato describe la implementación prevista al empezar el proyecto, no evidencia de implementación. El estado real está en `docs/handoff/STATE.md` y al final de `AUDIT.md`.

Decisiones posteriores que prevalecen: diez identidades cromáticas aprobadas (§§1–2 hablaban de paleta pendiente), resultados en memoria en lugar de SQLite (ADR 0005), caché de borrado en lugar de papelera (ADR 0003) y motor en un solo crate.

## 1. Objetivo y límites
Construir una aplicación de escritorio gratuita y de código abierto para Windows, macOS y Linux. Detectar duplicados exactos, localizar sus rutas, estimar el espacio redundante y facilitar decisiones de organización. Incluye buscador, similares, organizador, rastreador e historial. El motor de dominio es Rust. La primera distribución es GitHub Releases. No servidor, cuenta, telemetría, IA, MCP dentro de la app, dominio, SEO ni SEM en V1. La paleta definitiva no está elegida.

## 2. UI/UX congelada
Tomar `docs/design/screens/` como referencia de diseño, no como código funcional. Importar `assets/brand/` sin alterar geometría; conservar los SVG de marca, no reconstruirlos. Usar `assets/icons/` y `assets/icon-registry.json` mediante un registro semántico, no una librería genérica ni imágenes generadas. Verificar cada asociación en contexto. Las pantallas PNG/SVG son maquetas; el material histórico de `docs/design/archive/` no prevalece. Navegación horizontal, blanco/negro/grises, tipografía legible, contornos definidos, profundidad 2.5D mediante sombras sólidas desplazadas y capas planas según `docs/design/depth/DEPTH_SPEC.md`, sin brillos, degradados ni decoración. Las variantes de depth/ son referencia del tratamiento de superficies; screens/ conserva estructura y marca. Respetar controles nativos de cada SO. No introducir colores sin aprobación.

Resumen: espacio analizado, estimación recuperable, archivos, copias, grupos exactos y similares; barra proporcional; mapa por carpeta/tipo/antigüedad y lista equivalente; inspector con rutas exactas. Buscar: filtros, resultados paginados. Duplicados: grupos, rutas, tamaños, sugerencia explicable y selección manual. Similares: explicar diferencias, solicitar contexto, excluir de recuperación automática. Organizar: previsualizar origen y destino, conflictos y aprobación. Rastreador: opt-in, solo carpetas seleccionadas, pausa y reescaneo. Historial: resultados por archivo y errores, nunca fingir reversibilidad. Ajustes: carpetas, exclusiones, rendimiento y seguimiento. Estados vacíos, errores, permisos denegados, cancelación y foco accesible en cada pantalla.

Corrección de handoff: las dos filas de ubicaciones de Descargas de 14-mapa-detalle.svg se han corregido con downloads y folder, y se ha regenerado el PNG. Verificar de nuevo las asociaciones al implementar. Las maquetas archivadas pueden conservar el defecto anterior. Diferenciar navegación, métricas y acciones mediante un registro de iconos; la repetición del mismo icono para la misma función es correcta. Verificar a 16/24 px, modo de alto contraste, teclado, escalas 100/150/200 % y nombres de archivo largos. No presentar el treemap como cuantitativamente exacto si el área no se calcula con datos reales.

## 3. Arquitectura propuesta
Rust estable + Cargo workspace. Tauri 2 como adaptador de escritorio, React + TypeScript + Vite como UI. No Electron, servidor local HTTP ni Python en runtime. Rust implementa el 100 % de decisiones de dominio y las operaciones de archivos. SQLite local para el índice y el historial, guardado en el directorio de datos de la app; la fase de lectura no modifica carpetas analizadas (el índice propio sí se escribe). No acceso directo general al filesystem desde JavaScript. IPC explícito y capacidades mínimas, sin shell genérico, contenido remoto ni ejecución de comandos suministrados por UI.

Estructura sugerida:
- crates/fmf-core: tipos, reglas de grupos, estimaciones, recomendaciones y planes; lógica independiente de Tauri.
- crates/fmf-fs: recorrido, identidad nativa, lectura segura, hashing, papelera, movimiento y adaptadores por SO.
- crates/fmf-store: SQLite, migraciones, índice, historial y recuperación tras interrupción.
- src-tauri: comandos, autorización, eventos, estados de jobs y configuración de seguridad.
- src/: frontend, componentes, vistas, registro de iconos, traducciones.
- tests/fixtures: datos sintéticos generados en directorios temporales; nunca archivos personales.
- docs/: ADRs, especificaciones, amenazas, auditoría, benchmarks y release checklist.

Dependencias candidatas: walkdir, blake3, rayon (con límites de concurrencia), rusqlite, notify, trash, serde, thiserror, tempfile. Evaluar mantenimiento, licencia, advisories, compatibilidad y alternativas antes de fijar versiones. No añadir plugins por moda. Guardar Cargo.lock y lockfile del frontend. En core, prohibir unsafe propio salvo excepción justificada y revisada; aislar adaptadores que necesiten APIs nativas.

## 4. Contrato de lectura y verificación
El selector nativo concede alcance a directorios concretos; no recorrer todo el disco por defecto. Identificar los archivos por identidad física del SO (volumen + identificador; en Unix dispositivo/inodo, en Windows identidad de archivo/volumen), no solo por ruta. Conservar rutas nativas sin conversiones destructivas a UTF-8. Excluir enlaces simbólicos, junctions/reparse points no admitidos, montajes no autorizados, archivos especiales, protegidos y placeholders de nube. No elevar privilegios. Informar archivos omitidos y errores.

Pipeline: enumeración -> tamaño lógico -> candidatos de tamaño igual -> hash parcial opcional -> hash completo en bloques (BLAKE3 propuesto) -> comparación byte a byte de candidatos finales -> grupos exactos. El hash parcial no verifica identidad. Si el archivo cambia, no es verificable: invalidar la entrada y volver a escanear. Mantener colas acotadas, cancelar entre bloques, limitar lecturas simultáneas según dispositivo; medir antes de prometer velocidad. El índice es caché, no autorización.

Estadísticas: copias redundantes = suma de (n-1) sobre grupos de archivos físicos independientes; no contar hard links como copias físicas nuevas. Tamaño lógico redundante = suma de tamaños de copias candidatas a retirar, conservando al menos una independiente. No equiparar tamaño lógico con bytes físicos liberables: sparse files, clones/reflinks, compresión, snapshots y papelera alteran el resultado. Mostrar estimación, no garantía, y separar similares. Atribuir cada copia redundante a una única ubicación mediante una sugerencia determinista de conservación; al cambiar selección, recalcular. No duplicar agregados de carpetas anidadas. El espacio realmente liberado solo se informa si se mide con las limitaciones correspondientes.

Recomendación: preferir archivo organizado fuera de Descargas, luego decisión explícita si hay empate o ambigüedad. Descargas se reconoce mediante directorios conocidos del SO, no solo el nombre de la carpeta. Nunca seleccionar acciones automáticamente. Nombre igual o semejante sin identidad de contenido => grupo similar, nunca duplicado exacto. En V1, similares por nombre normalizado y metadatos visibles; no prometer similitud semántica. Solicitar contexto antes de recomendar una acción.

## 5. Contrato de escritura y seguridad
Estados: ReadOnly -> PlanDraft -> Reviewed -> Authorized -> Revalidating -> Executing -> Completed/Partial/Blocked. El backend guarda plan inmutable con ID, versión del índice, operaciones exactas, identidad de fuente y copia conservada, destino y estimación. Una confirmación explícita de la UI autoriza exclusivamente ese plan; token de un solo uso, vinculado al digest del plan, con caducidad; modificaciones invalidan autorización. No pretender que un token sustituye un límite de confianza si el frontend está comprometido: IPC estrecho, CSP y validación backend obligatorios.

Antes de cada operación, revalidar alcance, rutas y ancestros, identidad, contenido exacto, estado de copia conservada, destino y disponibilidad de volumen. Evitar TOCTOU mediante handles/APIs nativas cuando sea viable, no seguir enlaces y rechazar situaciones que no puedan hacerse seguras; documentar riesgo residual de cambios concurrentes. Si la copia a conservar desaparece o cambia, bloquear el grupo. El backend nunca acepta rutas arbitrarias del frontend para eliminar. Sin borrado permanente en V1, sin vaciar papelera, sin fallback a unlink/remove_file si papelera falla. Si no puede garantizarse el contrato de un backend concreto, deshabilitar esa operación en ese entorno.

Organizar: proponer movimiento/renombrado, detectar colisiones incluyendo case sensitivity, sin sobreescritura. Inicialmente limitar a mismo volumen si el adaptador no dispone de un flujo cross-volume seguro. No seguir enlaces, no mover directorios recursivamente en V1 sin validación específica. No ejecutar reglas automáticas del rastreador. Historial registra estado por operación (pendiente, éxito, fallo, desconocido); journal previo a escritura, recuperación de operaciones interrumpidas sin reintento automático de mutaciones. Restauración desde papelera por el SO cuando disponible; no prometer deshacer universal. El historial y el índice pueden contener rutas privadas: no subirlos ni exportarlos sin petición.

## 6. IPC propuesto (nombres sujetos a ADR)
select_scope, start_scan, cancel_scan, get_scan_state, get_summary, list_storage_nodes, list_files, list_duplicate_groups, get_duplicate_group, list_similar_groups, save_user_context, propose_organization, create_plan, get_plan, authorize_plan, execute_plan, list_history, set_watch_scope, pause_watch, update_settings. Consultas paginadas, eventos de progreso limitados, IDs opacos, errores tipados, ningún comando de shell o delete genérico. Autorización se consume solo una vez; impedir doble ejecución concurrente. Separar tests del core de tests de IPC y UI.

## 7. Roadmap y commits
Cada fase termina con cambios pequeños y trazables: asunto Conventional Commits + cuerpo (motivo, alcance, pruebas, riesgos). Sin inventar resultados de tests. No mezclar cambios de marca y motor.

0. `chore(repo): initialize rust workspace and release safeguards` — ADR de stack/licencia, no-reply de GitHub, .gitignore, CI, estructura, importar assets y revisar secretos. Gate: historial limpio y pruebas base. Empezar local o privado hasta revisión; publicar finalmente en público previa aprobación.
1. `feat(scanner): enumerate authorized folders without mutation` — scope, identidades, exclusiones, cancelación, errores. Gate: fixtures y comprobación de no modificación en cada SO.
2. `feat(core): verify exact duplicate groups and calculate logical savings` — pipeline, comparación final, hard links, carreras, recomendaciones y métricas. Gate: tests adversariales y determinismo.
3. `feat(index): persist scan snapshots and paginated search` — SQLite, migraciones, caché invalidable, filtros, índices. Gate: reescaneo, corrupción y cancelación controlados.
4. `feat(ui): implement monochrome dashboard and storage explorer` — navegación, iconos, treemap real, inspector, lista alternativa, búsqueda y estados. Gate: coherencia numérica y screenshots de tres SO; UI no bloqueada.
5. `feat(review): compare copies and request context for similar files` — rutas, comparación, sugerencias, selección vacía por defecto, similares fuera del ahorro. Gate: ninguna mutación y tests de selección.
6. `feat(safety): authorize immutable plans and move verified copies to trash` — autorización, revalidación, papelera y registro de resultados. Gate: auditoría de carreras, conservación y pruebas nativas en directorios temporales. No publicar limpieza si falla.
7. `feat(organizer): preview and apply approved moves without overwrites` — conflictos, planes, operaciones de movimiento seguras. Gate: colisiones, fallos parciales y recuperación.
8. `feat(watcher): track opted-in folders and invalidate stale results` — notify, eventos perdidos, debounce, rescan, pausa. Gate: sin acciones automáticas, revalidación de índice y uso de recursos.
9. `test(security): validate cross-platform invariants and supply chain` — amenazas, test corpus, análisis de dependencias, secretos, accesibilidad y rendimiento. Gate: sin defectos bloqueantes abiertos.
10. `ci(release): package and verify installers for supported platforms` — binarios, firma/notarización si procede, hashes, SBOM, procedencia, smoke tests, README. Gate: autorización del mantenedor, versión pública solo tras revisión.

La primera milestone útil puede ser v0.1.0-alpha de diagnóstico de solo lectura; no anunciarla como versión con limpieza. La V1 completa exige organizador, rastreador y similares además de la limpieza, según el alcance del propietario.

## 8. GitHub y privacidad del desarrollador
Antes del primer commit, activar Keep my email address private y bloqueo de pushes que expongan correo privado, copiar el noreply exacto de GitHub. `git config --local user.name "<alias autorizado>"` y `git config --local user.email "<noreply exacto>"`. Revisar `git log --all --format='%an <%ae> | %cn <%ce>'`, metadata de tags, remotos, documentación, screenshots, logs, certificados y artefactos. No inventar cuenta, alias ni email. No usar `git add .` sin inspeccionar el diff y los ficheros. No incluir .env, tokens, claves, bases locales, rutas reales, dumps, archivos de usuario, prompts ni configuraciones privadas de herramientas. Revisar también el índice Git, la historia, los cuerpos de commit y la metadata; una regla de exclusión no elimina archivos ya versionados. No ocultar atribuciones o avisos que una licencia exija. Si ya hay secretos en historial, detener publicación, rotar y limpiar con autorización; no basta con borrarlos del último commit. Revisión de PR, checks requeridos cuando disponibles, permisos de Actions mínimos, acciones fijadas por SHA, backups locales sin secretos. Firma de código puede revelar identidad legal: explicar al propietario antes de contratar o emitir certificados. Licencia de código Apache-2.0 propuesta, pendiente de decisión; aclarar derechos de marca y assets por separado.

## 9. Compilación y distribución
En cada SO instalar toolchain Rust estable, dependencias oficiales de Tauri y Node LTS para build de UI. Desde checkout aprobado, `npm ci`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `npm run test`, `npm run build`, `npm run tauri build` (scripts a configurar y verificar). No asumir que pasar CI equivale a probar instaladores. Windows x64: NSIS .exe o MSI; macOS Intel y ARM: .dmg por arquitectura o universal probado; Linux x64: AppImage y .deb con baseline de glibc/WebKitGTK declarada. Otras arquitecturas según demanda y pruebas. CI matriz por runner nativo; macOS Developer ID y notarización para distribución fuera de Store; Windows firma de código y SmartScreen requieren comprobación y pueden tener costes; no prometer firma gratuita ni ausencia de avisos. Probar instalación, arranque, permisos, papelera y desinstalación en sistemas reales o VM adecuados. Generar SHA256SUMS, SBOM, notas de release y attestations si disponibles. Un checksum no sustituye firma ni procedencia autenticada. Publicar releases sin autoactualización en V1 salvo diseño auditado separado.

## 10. Auditoría y criterios de salida
Pruebas obligatorias: mismo contenido con nombres distintos; mismo nombre y contenido distinto; vacíos; archivos enormes; hard links; symlinks/junctions; carpetas solapadas; unicode y nombres no UTF-8; rutas largas; case sensitivity; permisos denegados; archivo cambiante; eliminación externa del original; discos desconectados; placeholders; colisión de destino; papelera ausente; doble confirmación; plan caducado o alterado; cierre durante acción; watcher con eventos perdidos; UI accesible y cifras reconciliadas.

Usar fixtures sintéticos y directorios temporales. Registrar entorno, comandos, resultados reales, evidencia, severidad y corrección en AUDIT.md. Ejecutar cargo audit/cargo deny, revisión de dependencias JS, secret scanning (por ejemplo Gitleaks) y revisión manual del IPC. No afirmar que una herramienta cubre todos los riesgos. Auditoría independiente del autor de las operaciones destructivas. Criterios de rendimiento propuestos, no medidos: RAM acotada al crecer archivos, respuesta UI durante escaneo, cancelación y latencias p50/p95; medir 10k/100k/1M entradas según hardware y corpus, HDD/SSD, caché fría/caliente, bytes leídos y comparación con baseline. No inventar benchmarks.

Bloqueantes de release: pérdida de última copia, escritura sin aprobación, bypass de scope, borrado permanente, sobreescritura, fuga de secretos, datos inconsistentes, error de instalador, o plataforma declarada sin prueba. No suprimir alertas para aprobar release. Distinguir auditado, probado y pendiente. Si un riesgo no se puede mitigar, bloquear la capacidad correspondiente y documentar.

## 11. Coordinación de agentes
Dirección de diseño: UI/UX, especificación, revisión de evidencia y criterios. Desarrollo: implementación, tests, commits y preparación CI. Un único responsable por área (core, UI, seguridad, release); evitar ediciones simultáneas del mismo archivo. Herramientas de desarrollo: inspeccionar capacidades reales y permisos antes de usar; activar solo las que resuelvan una tarea concreta. No instalar plugins ni ejecutar acciones remotas sin autorización. El mantenedor aprueba licencia, identidad Git, publicación y credenciales de firma. Cada handoff incluye diff, pruebas ejecutadas, riesgos, siguientes pasos y commit ID real.

## 12. Referencias técnicas oficiales consultadas (15/12/2026)
- Tauri capabilities: https://v2.tauri.app/security/capabilities/
- Tauri runtime authority: https://v2.tauri.app/security/runtime-authority/
- Tauri distribución: https://v2.tauri.app/distribute/
- Tauri firma macOS: https://v2.tauri.app/distribute/sign/macos/
- Rust filesystem y carreras: https://doc.rust-lang.org/stable/std/fs/
- GitHub email: https://docs.github.com/en/account-and-profile/concepts/email-addresses
- GitHub attestations: https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations
- Crate trash: https://docs.rs/trash/latest/trash/

Estas referencias fundamentan capacidades generales; no certifican la implementación. Las decisiones propuestas deben convertirse en ADRs y ser probadas.
