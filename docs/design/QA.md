# QA de assets — handoff

## Comprobaciones de esta entrega
- SVG de marca y PNG de marca conservados byte por byte respecto a v2.
- 50 iconos individuales importados; XML de todos los SVG del árbol validado.
- Sustitución puntual de las dos asociaciones de vídeo incorrectas en Descargas y Descargas / Archivos; regeneración PNG 2160 × 1350 y mosaico.
- ICO e ICNS generados a partir del SVG monocromático original; pendiente prueba de empaquetado nativo.
- Las pruebas históricas de v2 se reproducen abajo como antecedentes, no se afirma haber repetido todas ellas.
- No se ha compilado código Rust ni auditado una implementación.

## Registro histórico v2 (anterior a la corrección)

```text
FMF / Control de calidad
50 iconos: geometría SVG distinta y rasterizaciones diferentes a 16, 24 y 96 px; sin recorte en el límite del lienzo.
297 instancias sustituidas en 14 pantallas. 42 ajustes de asociación semántica.
Marca: todos los archivos de brand idénticos al original.

Cambios semánticos:
01-windows.svg | Duplicados | copies | duplicates
01-windows.svg | 26 | similar | similar-groups
01-windows.svg | Tipo | files | file-type
01-windows.svg | Antigüedad | history | age
02-macos.svg | Duplicados | copies | duplicates
02-macos.svg | 26 | similar | similar-groups
02-macos.svg | Tipo | files | file-type
02-macos.svg | Antigüedad | history | age
03-linux.svg | Duplicados | copies | duplicates
03-linux.svg | 26 | similar | similar-groups
03-linux.svg | Tipo | files | file-type
03-linux.svg | Antigüedad | history | age
04-buscar.svg | Duplicados | copies | duplicates
04-buscar.svg | Ver grupo de duplicados | copies | duplicates
05-duplicados.svg | Duplicados | copies | duplicates
05-duplicados.svg | proyecto_final.zip | copies | duplicates
05-duplicados.svg | Conservar | check | select
05-duplicados.svg | C:\Users\Alex\Downloads\proyecto_final.zip | files | archive
05-duplicados.svg | Seleccionada | check | select
05-duplicados.svg | C:\Users\Alex\Downloads\Archivos\proyecto_final (1).zip | files | archive
06-similares.svg | Duplicados | copies | duplicates
07-organizar.svg | Duplicados | copies | duplicates
07-organizar.svg | Descargas | folder | downloads
08-rastreador.svg | Duplicados | copies | duplicates
08-rastreador.svg | Activar seguimiento | scan | play
08-rastreador.svg | Actualizar índice | scan | refresh
09-historial.svg | Duplicados | copies | duplicates
10-ajustes.svg | Duplicados | copies | duplicates
10-ajustes.svg | Apariencia | settings | appearance
11-seleccion.svg | Duplicados | copies | duplicates
11-seleccion.svg | Descargas | check | select
11-seleccion.svg | Vídeos | check | select
11-seleccion.svg | Imágenes | check | select
11-seleccion.svg | Documentos | check | select
11-seleccion.svg | Escritorio | check | select
12-analisis.svg | Duplicados | copies | duplicates
12-analisis.svg | Agrupar por tamaño | files | group-size
12-analisis.svg | Verificar contenido | copies | check
13-confirmacion.svg | Duplicados | copies | duplicates
14-mapa-detalle.svg | Duplicados | copies | duplicates
14-mapa-detalle.svg | Descargas | files | videos
14-mapa-detalle.svg | Descargas / Archivos | files | videos

Iconos disponibles para controles futuros o no visibles en estas maquetas: audio, code, grid, help, minus, sheet, storage
No se han realizado pruebas de usabilidad ni de ejecución nativa.

```

## Revisión 2.5D
Se añadieron sombras planas a las siguientes variantes. Validación estructural: al retirar los rectángulos añadidos, el árbol SVG coincide exactamente con la base; las 14 variantes se han renderizado sin errores. No es una prueba de UX nativa.

- 01-windows.svg: 5 caras de sombra.
- 02-macos.svg: 5 caras de sombra.
- 03-linux.svg: 5 caras de sombra.
- 04-buscar.svg: 4 caras de sombra.
- 05-duplicados.svg: 4 caras de sombra.
- 06-similares.svg: 6 caras de sombra.
- 07-organizar.svg: 3 caras de sombra.
- 08-rastreador.svg: 5 caras de sombra.
- 09-historial.svg: 2 caras de sombra.
- 10-ajustes.svg: 5 caras de sombra.
- 11-seleccion.svg: 3 caras de sombra.
- 12-analisis.svg: 3 caras de sombra.
- 13-confirmacion.svg: 3 caras de sombra.
- 14-mapa-detalle.svg: 5 caras de sombra.
