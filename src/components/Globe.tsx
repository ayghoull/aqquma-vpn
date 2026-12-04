import { useEffect, useRef, useState } from "react";
import * as T from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import { geoContains } from "d3-geo";
import type {
  FeatureCollection,
  Feature,
  Polygon,
  MultiPolygon,
} from "geojson";
import land from "../lib/land-points.json";
import countryData from "../lib/countries.json";
import {
  fitRoute,
  hasRouteLocation,
  MARKER_RADIUS,
  MIN_ROUTE_ANGLE,
  MOSCOW,
  point,
  RaisedRoute,
  ROUTE_SEGMENTS,
} from "../lib/route-geometry";
import type { Server } from "../lib/types";
import { Flag } from "./Controls";
interface Props {
  servers: Server[];
  selected: string | null;
  phase: "idle" | "connecting" | "connected";
  sessionKey?: string | number;
  accent: string;
  reduced: boolean;
}
const ROUTE_DURATION_MS = 2400;
const TUBE_SIDES = 6;
const TOUR_AXIS = new T.Vector3(0, 1, 0);
const MOSCOW_DIRECTION = point(MOSCOW.lat, MOSCOW.lng);
const MOSCOW_POSITION = MOSCOW_DIRECTION.clone().multiplyScalar(MARKER_RADIUS);
const IDLE_ROTATION = new T.Quaternion().setFromUnitVectors(
  point(38, 22),
  new T.Vector3(0, 0, 1),
);
const countries = (countryData as FeatureCollection<Polygon | MultiPolygon>)
  .features;
const names: Record<string, string> = {
  Finland: "Финляндия",
  Sweden: "Швеция",
  Norway: "Норвегия",
  Germany: "Германия",
  France: "Франция",
  Russia: "Россия",
  Estonia: "Эстония",
  Latvia: "Латвия",
  Lithuania: "Литва",
  Poland: "Польша",
  Ukraine: "Украина",
  Belarus: "Беларусь",
  Netherlands: "Нидерланды",
  Italy: "Италия",
  Spain: "Испания",
  Turkey: "Турция",
  China: "Китай",
  Japan: "Япония",
  "United Kingdom": "Великобритания",
  "United States of America": "США",
  Canada: "Канада",
  Brazil: "Бразилия",
  Australia: "Австралия",
  India: "Индия",
  Kazakhstan: "Казахстан",
  Switzerland: "Швейцария",
  Austria: "Австрия",
  Denmark: "Дания",
};
function boundary(c: Feature<Polygon | MultiPolygon>) {
  const vertices: T.Vector3[] = [];
  const rings =
    c.geometry.type === "Polygon"
      ? c.geometry.coordinates
      : c.geometry.coordinates.flat();
  for (const ring of rings)
    for (let i = 1; i < ring.length; i++) {
      const a = point(ring[i - 1][1], ring[i - 1][0], 1.006),
        b = point(ring[i][1], ring[i][0], 1.006);
      const count = Math.max(1, Math.ceil(a.angleTo(b) / 0.025));
      for (let j = 0; j < count; j++)
        vertices.push(
          a
            .clone()
            .lerp(b, j / count)
            .normalize()
            .multiplyScalar(1.006),
          a
            .clone()
            .lerp(b, (j + 1) / count)
            .normalize()
            .multiplyScalar(1.006),
        );
    }
  return new T.BufferGeometry().setFromPoints(vertices);
}
export default function Globe(props: Props) {
  const host = useRef<HTMLDivElement>(null),
    label = useRef<HTMLDivElement>(null),
    hoverLabel = useRef<HTMLDivElement>(null),
    originLabel = useRef<HTMLDivElement>(null),
    live = useRef(props);
  live.current = props;
  const [failed, setFailed] = useState(false),
    selected = props.servers.find(
      (s) => s.id === props.selected && hasRouteLocation(s),
    );
  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let renderer: T.WebGLRenderer;
    try {
      renderer = new T.WebGLRenderer({
        alpha: true,
        antialias: true,
        powerPreference: "low-power",
      });
      setFailed(false);
    } catch {
      setFailed(true);
      return;
    }
    renderer.setPixelRatio(Math.min(devicePixelRatio, 1.75));
    renderer.setClearColor(0, 0);
    element.appendChild(renderer.domElement);
    const scene = new T.Scene(),
      camera = new T.PerspectiveCamera(40, 1, 0.1, 20),
      globe = new T.Group();
    scene.add(globe);
    camera.position.z = 3.15;
    globe.quaternion.copy(IDLE_ROTATION);
    const resources: Array<{ dispose: () => void }> = [];
    const own = <R extends { dispose: () => void }>(r: R) => {
      resources.push(r);
      return r;
    };
    const sphere = new T.Mesh(
      own(new T.SphereGeometry(1, 64, 48)),
      own(new T.MeshBasicMaterial({ color: 0x0a1117 })),
    );
    globe.add(sphere);
    const sprite = document.createElement("canvas");
    sprite.width = sprite.height = 32;
    const ctx = sprite.getContext("2d")!,
      gradient = ctx.createRadialGradient(16, 16, 0, 16, 16, 16);
    gradient.addColorStop(0, "rgba(255,255,255,1)");
    gradient.addColorStop(0.48, "rgba(255,255,255,.85)");
    gradient.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, 32, 32);
    const texture = own(new T.CanvasTexture(sprite));
    const dotsMaterial = own(
      new T.PointsMaterial({
        color: 0x789b9c,
        size: 0.0085,
        map: texture,
        depthWrite: false,
        transparent: true,
        opacity: 0.48,
      }),
    );
    globe.add(
      new T.Points(
        own(
          new T.BufferGeometry().setFromPoints(
            land.map(([lat, lng]) => point(lat, lng, 1.003)),
          ),
        ),
        dotsMaterial,
      ),
    );
    const countryGeometries = countries.map((c) => own(boundary(c))),
      borderMaterial = own(
        new T.LineBasicMaterial({
          color: 0x779594,
          transparent: true,
          opacity: 0.23,
        }),
      );
    const allBorders = new Float32Array(
      countryGeometries.reduce(
        (n, g) => n + g.attributes.position.array.length,
        0,
      ),
    );
    let offset = 0;
    for (const g of countryGeometries) {
      allBorders.set(g.attributes.position.array, offset);
      offset += g.attributes.position.array.length;
    }
    globe.add(
      new T.LineSegments(
        own(
          new T.BufferGeometry().setAttribute(
            "position",
            new T.BufferAttribute(allBorders, 3),
          ),
        ),
        borderMaterial,
      ),
    );
    const selectedMaterial = own(
        new T.LineBasicMaterial({
          color: live.current.accent,
          transparent: true,
          opacity: 0.7,
        }),
      ),
      hoverMaterial = own(
        new T.LineBasicMaterial({
          color: live.current.accent,
          transparent: true,
          opacity: 1,
        }),
      );
    const activeBoundary = new T.LineSegments(
        countryGeometries[0],
        selectedMaterial,
      ),
      hoverBoundary = new T.LineSegments(countryGeometries[0], hoverMaterial);
    activeBoundary.visible = hoverBoundary.visible = false;
    globe.add(activeBoundary, hoverBoundary);
    const fillMaterial = own(
        new T.PointsMaterial({
          color: live.current.accent,
          size: 0.012,
          map: texture,
          transparent: true,
          opacity: 0.62,
          depthWrite: false,
        }),
      ),
      fillPoints = new T.Points(new T.BufferGeometry(), fillMaterial);
    fillPoints.visible = false;
    globe.add(fillPoints);
    const serverPoints = new T.Points(
      new T.BufferGeometry(),
      own(
        new T.PointsMaterial({
          color: 0xd4e7e5,
          size: 0.025,
          map: texture,
          transparent: true,
          opacity: 0.8,
          depthWrite: false,
        }),
      ),
    );
    globe.add(serverPoints);
    const accent = live.current.accent;
    const markerMat = own(new T.MeshBasicMaterial({ color: accent })),
      marker = new T.Mesh(own(new T.SphereGeometry(0.007, 16, 12)), markerMat);
    globe.add(marker);
    const haloMat = own(
        new T.MeshBasicMaterial({
          color: accent,
          transparent: true,
          opacity: 0.5,
          side: T.DoubleSide,
          depthWrite: false,
        }),
      ),
      halo = new T.Mesh(own(new T.RingGeometry(0.025, 0.029, 48)), haloMat);
    globe.add(halo);
    const originMarker = new T.Mesh(
      own(new T.SphereGeometry(0.0105, 16, 12)),
      own(new T.MeshBasicMaterial({ color: 0xe4f7f2 })),
    );
    originMarker.position.copy(MOSCOW_POSITION);
    globe.add(originMarker);
    const emptyArc = own(new T.BufferGeometry());
    const revealLimit = { value: 0 };
    const arcLayers = [
      { radius: 0.0026, opacity: 0.91, order: 2 },
      { radius: 0.0065, opacity: 0.22, order: 1 },
      { radius: 0.012, opacity: 0.07, order: 0 },
    ].map(({ radius, opacity, order }) => {
      const material = own(
        new T.MeshBasicMaterial({
          color: accent,
          transparent: true,
          depthWrite: false,
          blending: order === 2 ? T.NormalBlending : T.AdditiveBlending,
        }),
      );
      material.onBeforeCompile = (shader) => {
        shader.uniforms.routeReveal = revealLimit;
        shader.vertexShader = shader.vertexShader.replace(
          "#include <uv_vertex>",
          "#include <uv_vertex>\nvRouteProgress = uv.x;",
        );
        shader.vertexShader =
          "varying float vRouteProgress;\n" + shader.vertexShader;
        shader.fragmentShader =
          "uniform float routeReveal;\nvarying float vRouteProgress;\n" +
          shader.fragmentShader.replace(
            "#include <alphatest_fragment>",
            `if (vRouteProgress >= routeReveal) discard;
            diffuseColor.a *= 1.0 - smoothstep(routeReveal - 0.025, routeReveal, vRouteProgress);
            #include <alphatest_fragment>`,
          );
      };
      const mesh = new T.Mesh(emptyArc, material);
      mesh.renderOrder = order;
      mesh.visible = false;
      globe.add(mesh);
      return { mesh, radius, opacity };
    });
    const tracerMaterial = own(new T.MeshBasicMaterial({ color: accent }));
    const tracer = new T.Mesh(
      own(new T.SphereGeometry(0.0065, 12, 8)),
      tracerMaterial,
    );
    tracer.visible = false;
    globe.add(tracer);
    const releaseArc = () => {
      for (const { mesh } of arcLayers) {
        if (mesh.geometry !== emptyArc) mesh.geometry.dispose();
        mesh.geometry = emptyArc;
      }
    };
    const makeArcs = (routes: RaisedRoute[]) => {
      for (const { mesh, radius } of arcLayers) {
        const tubes = routes.map(
          (route) =>
            new T.TubeGeometry(route, ROUTE_SEGMENTS, radius, TUBE_SIDES),
        );
        if (tubes.length === 1) {
          mesh.geometry = tubes[0];
        } else if (tubes.length > 1) {
          mesh.geometry = mergeGeometries(tubes);
          tubes.forEach((tube) => tube.dispose());
        }
      }
    };
    const atmosphereMat = own(
      new T.ShaderMaterial({
        transparent: true,
        side: T.BackSide,
        depthWrite: false,
        blending: T.AdditiveBlending,
        uniforms: { tint: { value: new T.Color(accent) } },
        vertexShader:
          "varying vec3 n;varying vec3 p;void main(){n=normalize(normalMatrix*normal);vec4 v=modelViewMatrix*vec4(position,1.);p=normalize(-v.xyz);gl_Position=projectionMatrix*v;}",
        fragmentShader:
          "uniform vec3 tint;varying vec3 n;varying vec3 p;void main(){float a=pow(1.-abs(dot(n,p)),4.)*.17;gl_FragColor=vec4(tint,a);}",
      }),
    );
    globe.add(
      new T.Mesh(own(new T.SphereGeometry(1.025, 64, 48)), atmosphereMat),
    );
    let width = 0,
      height = 0,
      frame = 0,
      previous = 0,
      lastColor = "",
      endpointKey = "",
      locationsKey = "",
      hoverIndex = -1,
      lastHoverCheck = 0;
    let lastServers: Server[] | undefined,
      lastPhase: Props["phase"] = "idle",
      lastSession: Props["sessionKey"],
      lastFocusing = false,
      lastAspect = 0,
      route: RaisedRoute | null = null,
      routeCount = 0,
      locations: Server[] = [],
      autoRotation = IDLE_ROTATION.clone(),
      fit: ReturnType<typeof fitRoute> | null = null,
      transitionStart = 0,
      focusProgress = 1,
      arcProgress = 0,
      startDistance = camera.position.z,
      idleTime = 0,
      fadeStart = 0,
      lastDrawnSegments = 0;
    const startRotation = globe.quaternion.clone();
    const idleRotation = new T.Quaternion();
    const projectedOrigin = new T.Vector2();
    const projectedDestination = new T.Vector2();
    const world = new T.Vector3();
    const projection = new T.Vector3();
    const projectPin = (local: T.Vector3, screen: T.Vector2) => {
      world.copy(local).applyMatrix4(globe.matrixWorld);
      // A raised marker can remain visible above the limb. Test the sightline
      // against the globe itself instead of the marker's tangent hemisphere.
      const dz = world.z - camera.position.z;
      const rayLengthSq = world.x ** 2 + world.y ** 2 + dz ** 2;
      const closest = T.MathUtils.clamp(
        (-camera.position.z * dz) / rayLengthSq,
        0,
        1,
      );
      if (
        (world.x * closest) ** 2 +
          (world.y * closest) ** 2 +
          (camera.position.z + dz * closest) ** 2 <
        1 - 1e-5
      )
        return false;
      projection.copy(world).project(camera);
      if (Math.abs(projection.x) >= 0.95 || Math.abs(projection.y) >= 0.92) {
        return false;
      }
      screen.set(
        (projection.x * 0.5 + 0.5) * width,
        (0.5 - projection.y * 0.5) * height,
      );
      return true;
    };
    const placePin = (
      pin: HTMLDivElement | null,
      screen: T.Vector2,
      visible: boolean,
      below: boolean,
    ) => {
      if (!pin) return;
      pin.style.opacity = visible ? "1" : "0";
      if (visible) {
        pin.style.transform = `translate(${screen.x}px,${screen.y + (below ? 12 : -16)}px) translate(-50%,${below ? "0" : "-100%"})`;
      }
    };
    let pointer: T.Vector2 | null = null,
      active = document.visibilityState === "visible";
    const ray = new T.Raycaster();
    const move = (e: PointerEvent) => {
      const r = renderer.domElement.getBoundingClientRect();
      pointer = new T.Vector2(
        ((e.clientX - r.left) / r.width) * 2 - 1,
        (-(e.clientY - r.top) / r.height) * 2 + 1,
      );
      if (hoverLabel.current) {
        hoverLabel.current.style.left = `${Math.min(r.width - 160, e.clientX - r.left + 18)}px`;
        hoverLabel.current.style.top = `${e.clientY - r.top + 18}px`;
      }
    };
    const leave = () => {
      pointer = null;
    };
    renderer.domElement.addEventListener("pointermove", move);
    renderer.domElement.addEventListener("pointerleave", leave);
    const resize = new ResizeObserver(([e]) => {
      width = e.contentRect.width;
      height = e.contentRect.height;
      renderer.setSize(width, height);
      camera.aspect = width / Math.max(height, 1);
      camera.updateProjectionMatrix();
    });
    resize.observe(element);
    const visibility = () => {
      active = document.visibilityState === "visible";
      previous = 0;
    };
    document.addEventListener("visibilitychange", visibility);
    const systemReduced = window.matchMedia("(prefers-reduced-motion: reduce)");
    const draw = (time: number) => {
      frame = requestAnimationFrame(draw);
      if (!active || !width || !height) return;
      const p = live.current,
        interval = p.reduced ? 50 : 1000 / 30;
      if (previous && time - previous < interval) return;
      const dt = previous ? Math.min((time - previous) / 1000, 0.1) : 1 / 30;
      previous = time;
      if (lastColor !== p.accent) {
        [
          markerMat,
          haloMat,
          selectedMaterial,
          hoverMaterial,
          fillMaterial,
          ...arcLayers.map(({ mesh }) => mesh.material),
          tracerMaterial,
        ].forEach((m) => m.color.set(p.accent));
        atmosphereMat.uniforms.tint.value.set(p.accent);
        lastColor = p.accent;
        element.dataset.borderColor = p.accent;
      }
      if (lastServers !== p.servers) {
        lastServers = p.servers;
        const byLocation = new Map(
          p.servers
            .filter((server) => !server.isAuto && hasRouteLocation(server))
            .map((s) => [`${s.lat}:${s.lng}`, s]),
        );
        const nextKey = [...byLocation.keys()].sort().join("|");
        if (locationsKey !== nextKey) {
          locationsKey = nextKey;
          locations = [...byLocation.values()];
          serverPoints.geometry.dispose();
          serverPoints.geometry = new T.BufferGeometry().setFromPoints(
            locations.map((s) => point(s.lat, s.lng, 1.012)),
          );
        }
      }

      const reducedMotion = p.reduced || systemReduced.matches;
      const selectedServer = p.servers.find((s) => s.id === p.selected);
      const auto = selectedServer?.isAuto === true;
      const server =
        selectedServer && !auto && hasRouteLocation(selectedServer)
          ? selectedServer
          : undefined;
      const focusing =
        p.phase !== "idle" && (!!server || (auto && locations.length > 0));
      const nextEndpointKey = auto
        ? `auto:${locationsKey}`
        : server
          ? JSON.stringify([server.id, server.lat, server.lng])
          : "";
      const endpointChanged = endpointKey !== nextEndpointKey;
      if (endpointChanged) {
        endpointKey = nextEndpointKey;
        releaseArc();
        routeCount = 0;
        route = server
          ? new RaisedRoute(MOSCOW_DIRECTION, point(server.lat, server.lng))
          : null;
        if (route) {
          marker.position.copy(route.to).multiplyScalar(MARKER_RADIUS);
          halo.position.copy(marker.position);
          halo.lookAt(route.to.clone().multiplyScalar(2));
        }
      }
      const viewChanged =
        lastFocusing !== focusing || (focusing && endpointChanged);
      const newAttempt = p.phase === "connecting" && lastPhase !== "connecting";
      const newSession = p.sessionKey !== lastSession;
      if (viewChanged || (focusing && (newAttempt || newSession))) {
        startRotation.copy(globe.quaternion);
        startDistance = camera.position.z;
        transitionStart = time;
        focusProgress = arcProgress = 0;
        if (!focusing) fadeStart = time;
      }
      if (viewChanged) {
        const index =
          focusing && server
            ? countries.findIndex((country) =>
                geoContains(country, [server.lng, server.lat]),
              )
            : -1;
        activeBoundary.visible = fillPoints.visible = index >= 0;
        if (index >= 0) {
          activeBoundary.geometry = countryGeometries[index];
          fillPoints.geometry.dispose();
          fillPoints.geometry = new T.BufferGeometry().setFromPoints(
            land
              .filter(([lat, lng]) => geoContains(countries[index], [lng, lat]))
              .map(([lat, lng]) => point(lat, lng, 1.009)),
          );
        }
      }
      lastPhase = p.phase;
      lastSession = p.sessionKey;
      lastFocusing = focusing;

      if (focusing && route && (viewChanged || lastAspect !== camera.aspect)) {
        fit = fitRoute(route, camera.aspect, camera.fov);
        lastAspect = camera.aspect;
      }
      const elapsed = reducedMotion
        ? 1
        : Math.min(1, (time - transitionStart) / ROUTE_DURATION_MS);
      focusProgress = Math.max(focusProgress, elapsed);
      const eased = 1 - (1 - focusProgress) ** 4;
      if (focusing && fit && route) {
        globe.quaternion.slerpQuaternions(startRotation, fit.rotation, eased);
        camera.position.z = T.MathUtils.lerp(
          startDistance,
          fit.distance,
          eased,
        );
      } else if (focusing && auto) {
        if (viewChanged) {
          const center = locations
            .reduce(
              (direction, s) => direction.add(point(s.lat, s.lng)),
              MOSCOW_DIRECTION.clone().multiplyScalar(locations.length),
            )
            .normalize();
          autoRotation = new T.Quaternion()
            .setFromRotationMatrix(
              new T.Matrix4().lookAt(center, new T.Vector3(), TOUR_AXIS),
            )
            .invert();
        }
        globe.quaternion.slerpQuaternions(startRotation, autoRotation, eased);
        camera.position.z = T.MathUtils.lerp(
          startDistance,
          Math.max(3, 2.85 / Math.min(camera.aspect, 1)),
          eased,
        );
      } else {
        if (!reducedMotion) idleTime += dt;
        idleRotation
          .setFromAxisAngle(TOUR_AXIS, 0.32 * Math.sin(idleTime * 0.072))
          .multiply(IDLE_ROTATION);
        const idleDistance = Math.max(3.15, 2.95 / Math.min(camera.aspect, 1));
        globe.quaternion.slerpQuaternions(startRotation, idleRotation, eased);
        camera.position.z = T.MathUtils.lerp(
          startDistance,
          idleDistance,
          eased,
        );
      }

      let drawnSegments = 0;
      tracer.visible = false;
      if (focusing) {
        if (viewChanged && routeCount === 0) {
          const routes = auto
            ? locations.map(
                (s) => new RaisedRoute(MOSCOW_DIRECTION, point(s.lat, s.lng)),
              )
            : route
              ? [route]
              : [];
          const drawn = routes.filter(
            (candidate) => candidate.angle > MIN_ROUTE_ANGLE,
          );
          routeCount = drawn.length;
          makeArcs(drawn);
        }
        arcProgress = Math.max(arcProgress, elapsed);
        const reveal = 1 - (1 - arcProgress) ** 3;
        revealLimit.value = reveal * 1.025;
        drawnSegments = routeCount ? Math.floor(reveal * ROUTE_SEGMENTS) : 0;
        tracer.visible =
          !!route &&
          !reducedMotion &&
          drawnSegments > 0 &&
          drawnSegments < ROUTE_SEGMENTS;
        if (route && tracer.visible)
          route.getPointAt(drawnSegments / ROUTE_SEGMENTS, tracer.position);
      }
      const fadeOpacity = focusing
        ? 1
        : reducedMotion
          ? 0
          : Math.max(0, 1 - (time - fadeStart) / 450);
      if (focusing) lastDrawnSegments = drawnSegments;
      else if (fadeOpacity > 0 && routeCount > 0)
        drawnSegments = lastDrawnSegments;
      const arcsVisible = drawnSegments > 0 && fadeOpacity > 0;
      for (const { mesh, opacity } of arcLayers) {
        mesh.material.opacity = opacity * fadeOpacity;
        mesh.visible = arcsVisible;
      }
      element.dataset.arcCount = String(arcsVisible ? routeCount : 0);
      element.dataset.arcOpacity = (arcsVisible ? fadeOpacity : 0).toFixed(3);
      element.dataset.arcProgress = arcProgress.toFixed(3);
      element.dataset.arcDrawCount = String(
        drawnSegments ? drawnSegments + 1 : 0,
      );

      marker.visible = halo.visible = !!server;
      scene.updateMatrixWorld();
      camera.updateMatrixWorld();
      const originVisible = projectPin(MOSCOW_POSITION, projectedOrigin);
      const destinationVisible =
        !!server && projectPin(marker.position, projectedDestination);
      const pinsClose =
        originVisible &&
        destinationVisible &&
        Math.abs(projectedOrigin.x - projectedDestination.x) < 120 &&
        Math.abs(projectedOrigin.y - projectedDestination.y) < 44;
      const originBelow = projectedOrigin.y >= projectedDestination.y;
      placePin(
        originLabel.current,
        projectedOrigin,
        originVisible,
        pinsClose && originBelow,
      );
      placePin(
        label.current,
        projectedDestination,
        destinationVisible,
        pinsClose && !originBelow,
      );
      if (time - lastHoverCheck > 85) {
        lastHoverCheck = time;
        let next = -1;
        if (pointer) {
          ray.setFromCamera(pointer, camera);
          const hit = ray.intersectObject(sphere)[0];
          if (hit) {
            const local = globe.worldToLocal(hit.point.clone()).normalize(),
              lat = (Math.asin(local.y) * 180) / Math.PI,
              lng = (Math.atan2(local.x, local.z) * 180) / Math.PI;
            next = countries.findIndex((c) => geoContains(c, [lng, lat]));
          }
        }
        if (next !== hoverIndex) {
          hoverIndex = next;
          hoverBoundary.visible = next >= 0;
          if (next >= 0) hoverBoundary.geometry = countryGeometries[next];
          element.dataset.hoverCountry =
            next >= 0 ? String(countries[next].id) : "";
          if (hoverLabel.current) {
            const name =
              next >= 0 ? String(countries[next].properties?.name ?? "") : "";
            hoverLabel.current.textContent = names[name] || name;
            hoverLabel.current.style.opacity = next >= 0 ? "1" : "0";
          }
        }
      }
      element.dataset.cameraDistance = camera.position.z.toFixed(3);
      element.dataset.rotation = globe.quaternion.y.toFixed(5);
      element.dataset.focusProgress = focusProgress.toFixed(3);
      renderer.render(scene, camera);
    };
    frame = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      document.removeEventListener("visibilitychange", visibility);
      renderer.domElement.removeEventListener("pointermove", move);
      renderer.domElement.removeEventListener("pointerleave", leave);
      releaseArc();
      fillPoints.geometry.dispose();
      serverPoints.geometry.dispose();
      resources.forEach((r) => r.dispose());
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    };
  }, []);
  return (
    <div
      className="globe-view"
      ref={host}
      data-interactive="hover-only"
      data-origin="moscow"
      data-phase={props.phase}
      aria-label="Глобус. Наведите на страну, чтобы подсветить границы. Ручное вращение и масштабирование отключены."
    >
      <div ref={label} className="globe-pin">
        {selected && (
          <>
            {selected.country !== "??" && <Flag country={selected.country} />}
            <span>{selected.city || selected.name}</span>
          </>
        )}
      </div>
      <div ref={originLabel} className="user-pin">
        Вы
      </div>
      <div className="country-tooltip" ref={hoverLabel} />
      {failed && (
        <div className="globe-fallback">
          WebGL недоступен. Выберите сервер в списке.
        </div>
      )}
    </div>
  );
}
