import fs from "node:fs";
import { feature } from "topojson-client";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const topology = JSON.parse(
  fs.readFileSync(require.resolve("world-atlas/land-110m.json"), "utf8"),
);
const land = feature(topology, topology.objects.land);
const geometries =
  land.type === "FeatureCollection"
    ? land.features.map((f) => f.geometry)
    : [land.geometry];
const polygons = geometries.flatMap((g) =>
  g.type === "MultiPolygon" ? g.coordinates : [g.coordinates],
);
function ringContains([x, y], ring) {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i],
      [xj, yj] = ring[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi)
      inside = !inside;
  }
  return inside;
}
const dots = [];
for (let lat = -59; lat < 83; lat += 1.2) {
  const step = 1.2 / Math.max(0.2, Math.cos((lat * Math.PI) / 180));
  for (let lon = -180; lon < 180; lon += step) {
    if (
      polygons.some(
        (p) =>
          ringContains([lon, lat], p[0]) &&
          !p.slice(1).some((r) => ringContains([lon, lat], r)),
      )
    )
      dots.push([+lat.toFixed(2), +lon.toFixed(2)]);
  }
}
fs.writeFileSync("src/lib/land-points.json", JSON.stringify(dots));
const countriesTopology = JSON.parse(fs.readFileSync(require.resolve("world-atlas/countries-110m.json"), "utf8"));
const countries = feature(countriesTopology, countriesTopology.objects.countries);
fs.writeFileSync("src/lib/countries.json", JSON.stringify(countries,(_,v)=>typeof v==="number"?+v.toFixed(2):v));
console.log(
  `${dots.length} precomputed land points; Natural Earth via world-atlas (public domain).`,
);
