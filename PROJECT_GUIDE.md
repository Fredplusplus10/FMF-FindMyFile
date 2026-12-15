# FindMyFile — guía de desarrollo

FindMyFile es una aplicación de escritorio local, gratuita y de código abierto para Windows, macOS y Linux. El diseño base aprobado es monocromático y hay diez identidades cromáticas aprobadas; Monochrome es la predeterminada. No modificar la geometría del logotipo ni reinventar las pantallas.

## Contexto obligatorio
- `docs/handoff/PRODUCT_SPEC.md`: contrato técnico completo, límites de alcance, seguridad, roadmap y criterios de salida.
- `docs/design/screens/`: maquetas PNG/SVG vigentes, 14 pantallas y catálogo de iconos; no son software funcional.
- `assets/brand/`, `assets/icons/`, `assets/icon-registry.json`, `assets/installer/`: activos de referencia. No sustituir por bibliotecas genéricas ni modificar los SVG de marca.
- `docs/design/QA.md`: revisión y limitaciones. `docs/design/archive/` es histórico, no una fuente de diseño vigente.
- `docs/handoff/STATE.md`: actualizar tras cada fase, con evidencia real. Si no existe una decisión, registrar la duda y no inventarla.

## Reglas no negociables
Motor Rust; Tauri 2 y React/TypeScript propuestos como shell/UI. El motor controla todas las operaciones. No servidor, IA, MCP de producto, web comercial, cuenta o telemetría en V1. Los plugins de desarrollo no deben convertirse en dependencias de la aplicación.
El escaneo de carpetas autorizadas es de solo lectura respecto a los archivos del usuario. El índice propio puede escribirse en el directorio de datos de la app. Similares no equivalen a duplicados. Ningún cambio sobre archivos del usuario sin plan explícito, aprobación y revalidación; no borrar permanentemente, no sobrescribir, conservar al menos una copia independiente. Las pruebas usan directorios temporales sintéticos. Cualquier defecto de seguridad bloquea la capacidad afectada.

Mantener diseño horizontal, simple, neobrutalismo moderado, en grises, con profundidad 2.5D mediante sombras sólidas desplazadas y capas CSS según `docs/design/depth/DEPTH_SPEC.md`. Sin ilustraciones, brillos ni degradados. Las variantes de depth/ prevalecen para tratamiento de superficies; screens/ conserva estructura e iconografía. Mostrar cifras reconciliables, mapa proporcional y rutas. Las diez identidades de `src/identities/` forman parte de la aplicación. Cada una usa solo los colores de su paleta, también para avisos y operaciones: los estados se distinguen por icono, texto e intensidad. Los ZIP históricos de `docs/design/archive/` son privados y siguen fuera del runtime y de Git.

Vigencia: donde `docs/handoff/PRODUCT_SPEC.md` (§§1–2), `docs/design/depth/DEPTH_SPEC.md` o `docs/design/QA.md` hablen de grises, de paleta pendiente o de no introducir colores, describen el diseño base anterior a las identidades. Su estructura, iconografía y profundidad siguen vigentes. Los archivos de `docs/design/` no se editan porque un manifiesto de hashes los protege.

## Trabajo y relevo
La preparación y verificación del workspace precede a la implementación autorizada. Mantener el proyecto independiente de las herramientas de desarrollo utilizadas. Las instrucciones temporales se guardan fuera del historial Git y se retiran tras su uso. No trabajar a la vez sobre los mismos archivos. Guardar decisiones, cambios, pruebas y bloqueos en el estado del proyecto y auditoría. Commits pequeños con descripción y resultados comprobables; identidad local de Git con noreply exacto antes de cualquier commit. No publicar, firmar, instalar herramientas nuevas o gastar dinero sin la autorización correspondiente. No revelar rutas privadas, correos o credenciales en artefactos públicos.
