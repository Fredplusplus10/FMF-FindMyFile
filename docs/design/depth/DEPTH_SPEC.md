# FMF — profundidad 2.5D monocromática (última instrucción del propietario)

La última petición añade sombras y sensación de 3D dentro de 2D; prevalece sobre la prohibición anterior de toda profundidad. NO autoriza cambiar el logotipo, los 50 iconos, la navegación horizontal, la estructura aprobada ni elegir colores. Se mantiene una interfaz 2D, profesional y neobrutalista. El ZIP contiene 14 variantes de profundidad en SVG/PNG que conservan las pantallas base y añaden únicamente caras de sombra desplazadas; son referencias, no código de aplicación. El catálogo de iconos sigue en screens/00-iconografia.*.

## Jerarquía y reglas
- Nivel 0: fondo y filas de datos planos. Sin sombra en celdas del treemap: sus áreas deben seguir representando los datos, sin perspectiva ni extrusión que distorsione cantidades.
- Nivel 1: paneles principales con sombra sólida gris de 3 px a la derecha y 4 px abajo, sin blur. Contorno fino; radio 5 px. Mantener separación suficiente para no solapar contenido.
- Nivel 2: botones principales 2 × 3 px. Hover sube 1 px, al pulsar desciende a la cara de apoyo. Foco visible y estados deshabilitados distinguibles. No usar sombra como único indicador de selección o seguridad.
- Nivel 3: diálogo/inspector flotante, sombra 5 × 6 px si hace falta. No convertir todos los paneles en elementos flotantes. Sin sombras dentro de sombras.
- No brillos, luces neon, degradados, vidrio, skeuomorfismo, iconos dibujados, perspectiva de toda la ventana, animaciones constantes ni texturas. Sin cambios de marca o colores. Movimiento corto 100–140 ms; respetar prefers-reduced-motion. Los controles nativos de ventana no se alteran.
- El archivo depth-tokens.css es un ejemplo de implementación y no un frontend terminado. Usar SVG originales; la sensación de volumen se obtiene con CSS y capas 2D, no WebGL, Three.js ni motor 3D.

## Validación de diseño
Verificar la implementación visual con herramientas locales y datos sintéticos, incluyendo WebView real en cada SO. Los prototipos estáticos de piezas 2.5D son opcionales; no incorporar un runtime 3D ni regenerar iconos de marca. No instalar nuevas herramientas sin autorización.

## Criterios de aceptación
Comparar las 14 variantes con las bases planas; no mover textos, iconos ni geometría de gráficos. Validar en 100/150/200 % de escala, teclado, contraste, tamaños pequeños, rutas largas, estados de selección, hover y press, reduced motion; verificar que no hay clipping ni desplazamientos de layout. Las variantes son maquetas estáticas; la validación real de estados y los benchmarks se harán durante la implementación. No confundir profundidad visual con acción o progreso real.
