import { useEffect, useRef, useState } from "react";
import * as T from "three";
import { geoContains } from "d3-geo";
import type {
  FeatureCollection,
  Feature,
  Polygon,
  MultiPolygon,
} from "geojson";
import land from "../lib/land-points.json";
import countryData from "../lib/countries.json";
import type { Server, UserLocation } from "../lib/types";
import { Flag } from "./Controls";
interface Props {
  userLocation: UserLocation | null;
  servers: Server[];
  selected: string | null;
  phase: "idle" | "connecting" | "connected";
  accent: string;
  reduced: boolean;
}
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
const point = (lat: number, lng: number, r = 1) =>
  new T.Vector3(
    r * Math.cos((lat * Math.PI) / 180) * Math.sin((lng * Math.PI) / 180),
    r * Math.sin((lat * Math.PI) / 180),
    r * Math.cos((lat * Math.PI) / 180) * Math.cos((lng * Math.PI) / 180),
  );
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
    userLabel = useRef<HTMLDivElement>(null),
    live = useRef(props);
  live.current = props;
  const [failed, setFailed] = useState(false),
    selected = props.servers.find((s) => s.id === props.selected);
  const geometryKey = props.servers
    .map((s) => `${s.id}:${s.lat}:${s.lng}`)
    .join("|");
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
    globe.quaternion.setFromUnitVectors(point(38, 22), new T.Vector3(0, 0, 1));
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
          color: props.accent,
          transparent: true,
          opacity: 0.7,
        }),
      ),
      hoverMaterial = own(
        new T.LineBasicMaterial({
          color: props.accent,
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
          color: props.accent,
          size: 0.012,
          map: texture,
          transparent: true,
          opacity: 0.62,
          depthWrite: false,
        }),
      ),
      fillGeometry = own(new T.BufferGeometry());
    globe.add(new T.Points(fillGeometry, fillMaterial));
    const locations = [
      ...new Map(
        props.servers
          .filter((s) => s.country !== "??")
          .map((s) => [`${s.lat}:${s.lng}`, s]),
      ).values(),
    ];
    globe.add(
      new T.Points(
        own(
          new T.BufferGeometry().setFromPoints(
            locations.map((s) => point(s.lat, s.lng, 1.012)),
          ),
        ),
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
      ),
    );
    const markerMat = own(new T.MeshBasicMaterial({ color: props.accent })),
      marker = new T.Mesh(own(new T.SphereGeometry(0.007, 16, 12)), markerMat);
    globe.add(marker);
    const haloMat = own(
        new T.MeshBasicMaterial({
          color: props.accent,
          transparent: true,
          opacity: 0.5,
          side: T.DoubleSide,
          depthWrite: false,
        }),
      ),
      halo = new T.Mesh(own(new T.RingGeometry(0.025, 0.029, 48)), haloMat);
    globe.add(halo);
    const userMat = own(new T.MeshBasicMaterial({ color: 0xe4f7f2 }));
    const userMarker = new T.Mesh(
      own(new T.SphereGeometry(0.006, 16, 12)),
      userMat,
    );
    globe.add(userMarker);
    userMarker.visible = false;
    const arcGeometry = own(new T.BufferGeometry()),
      arcMat = own(
        new T.LineBasicMaterial({
          color: props.accent,
          transparent: true,
          opacity: 0,
          depthWrite: false,
        }),
      );
    const arc = new T.Line(arcGeometry, arcMat);
    globe.add(arc);
    let arcKey = "",
      arcStarted = 0,
      arcPoints: T.Vector3[] = [],
      userPosition = point(0, 0);
    const atmosphereMat = own(
      new T.ShaderMaterial({
        transparent: true,
        side: T.BackSide,
        depthWrite: false,
        blending: T.AdditiveBlending,
        uniforms: { tint: { value: new T.Color(props.accent) } },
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
      lastFocus = "",
      known = false,
      hoverIndex = -1,
      lastHoverCheck = 0;
    let location = point(0, 0),
      target = new T.Quaternion(),
      startRotation = globe.quaternion.clone(),
      startDistance = camera.position.z,
      transitionStart = 0;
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
          arcMat,
        ].forEach((m) => m.color.set(p.accent));
        atmosphereMat.uniforms.tint.value.set(p.accent);
        lastColor = p.accent;
        element.dataset.borderColor = p.accent;
      }
      const server = p.servers.find((s) => s.id === p.selected),
        focusing = p.phase !== "idle" && !!server && server.country !== "??",
        focusKey = `${server?.id ?? ""}:${focusing}`;
      if (lastFocus !== focusKey) {
        lastFocus = focusKey;
        known = !!server && server.country !== "??";
        startRotation = globe.quaternion.clone();
        startDistance = camera.position.z;
        transitionStart = time;
        activeBoundary.visible = false;
        fillGeometry.setFromPoints([]);
        if (known && server) {
          location = point(server.lat, server.lng, 1.016);
          target.setFromUnitVectors(
            point(server.lat, server.lng),
            new T.Vector3(0, 0.09, 1).normalize(),
          );
          marker.position.copy(location);
          halo.position.copy(location);
          halo.lookAt(location.clone().multiplyScalar(2));
          const index = countries.findIndex((c) =>
            geoContains(c, [server.lng, server.lat]),
          );
          activeBoundary.visible = focusing && index >= 0;
          if (index >= 0) {
            activeBoundary.geometry = countryGeometries[index];
            fillGeometry.setFromPoints(
              focusing
                ? land
                    .filter(([lat, lng]) =>
                      geoContains(countries[index], [lng, lat]),
                    )
                    .map(([lat, lng]) => point(lat, lng, 1.009))
                : [],
            );
          }
        }
      }
      const progress = Math.min(
        1,
        (time - transitionStart) / (p.reduced ? 1200 : 2400),
      );
      const user = p.userLocation;
      const nextArcKey = `${server?.id ?? ""}:${focusing}:${user?.lat ?? ""}:${user?.lng ?? ""}`;
      if (nextArcKey !== arcKey) {
        arcKey = nextArcKey;
        arcStarted = time;
        userMarker.visible = !!user;
        if (user) {
          userPosition = point(user.lat, user.lng, 1.016);
          userMarker.position.copy(userPosition);
        }
        if (user && server && focusing) {
          const from = point(user.lat, user.lng),
            to = point(server.lat, server.lng),
            rotation = new T.Quaternion().setFromUnitVectors(from, to);
          arcPoints = Array.from({ length: 129 }, (_, i) => {
            const t = i / 128;
            return from
              .clone()
              .applyQuaternion(new T.Quaternion().identity().slerp(rotation, t))
              .multiplyScalar(1.014 + 0.045 * Math.sin(Math.PI * t));
          });
          arcGeometry.setFromPoints(arcPoints);
          arcGeometry.setDrawRange(0, 0);
        }
      }
      if (user && userLabel.current) {
        const world = userPosition.clone().applyQuaternion(globe.quaternion),
          projection = world.clone().project(camera);
        const front =
          world
            .clone()
            .normalize()
            .dot(camera.position.clone().sub(world).normalize()) > 0.12;
        userLabel.current.style.transform = `translate(${(projection.x * 0.5 + 0.5) * width}px,${(-projection.y * 0.5 + 0.5) * height - 18}px) translate(-50%,-100%)`;
        userLabel.current.style.opacity =
          front &&
          Math.abs(projection.x) < 0.95 &&
          Math.abs(projection.y) < 0.95
            ? "1"
            : "0";
      }
      const arcProgress =
        focusing && user ? Math.min(1, (time - arcStarted) / 2600) : 0;
      arcMat.opacity +=
        ((focusing && user?.lat !== undefined ? 0.8 : 0) - arcMat.opacity) *
        Math.min(1, dt * 7);
      if (focusing && user)
        arcGeometry.setDrawRange(
          0,
          Math.max(0, Math.floor((1 - Math.pow(1 - arcProgress, 3)) * 129)),
        );
      element.dataset.arcProgress = arcProgress.toFixed(3);
      element.dataset.arcDrawCount = String(arcGeometry.drawRange.count);
      element.dataset.userLocation = user ? user.source : "none";
      // Quartic ease-out: fast opening movement and a slow, exact final approach.
      const eased = systemReduced.matches ? 1 : 1 - Math.pow(1 - progress, 4),
        idleDistance = Math.max(3.05, 2.95 / Math.min(camera.aspect, 1));
      if (focusing) {
        globe.quaternion.slerpQuaternions(startRotation, target, eased);
        camera.position.z = T.MathUtils.lerp(startDistance, 1.88, eased);
      } else {
        camera.position.z = T.MathUtils.lerp(
          startDistance,
          idleDistance,
          eased,
        );
        if (!systemReduced.matches)
          globe.rotateY(dt * (p.reduced ? 0.012 : 0.023));
      }
      marker.visible = halo.visible = known;
      if (known && label.current) {
        const world = location.clone().applyQuaternion(globe.quaternion),
          projected = world.clone().project(camera),
          front =
            world
              .clone()
              .normalize()
              .dot(camera.position.clone().sub(world).normalize()) > 0.15;
        label.current.style.transform = `translate(${(projected.x * 0.5 + 0.5) * width}px,${(-projected.y * 0.5 + 0.5) * height - 20}px) translate(-50%,-100%)`;
        label.current.style.opacity =
          front && Math.abs(projected.x) < 0.9 && Math.abs(projected.y) < 0.9
            ? "1"
            : "0";
      }
      if (time - lastHoverCheck > 85) {
        lastHoverCheck = time;
        let next = -1;
        if (pointer) {
          scene.updateMatrixWorld(true);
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
      element.dataset.focusProgress = progress.toFixed(3);
      renderer.render(scene, camera);
    };
    frame = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      document.removeEventListener("visibilitychange", visibility);
      renderer.domElement.removeEventListener("pointermove", move);
      renderer.domElement.removeEventListener("pointerleave", leave);
      resources.forEach((r) => r.dispose());
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    };
  }, [geometryKey]);
  return (
    <div
      className="globe-view"
      ref={host}
      data-interactive="hover-only"
      data-phase={props.phase}
      aria-label="Глобус. Наведите на страну, чтобы подсветить границы. Ручное вращение и масштабирование отключены."
    >
      <div ref={label} className="globe-pin">
        {selected && (
          <>
            <Flag country={selected.country} />
            <span>{selected.city}</span>
          </>
        )}
      </div>
      <div
        ref={userLabel}
        className="user-pin"
        title={
          props.userLocation?.source === "ip"
            ? "Приблизительно по IP"
            : "Геолокация устройства"
        }
      >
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
