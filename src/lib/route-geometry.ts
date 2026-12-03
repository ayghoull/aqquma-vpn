import { Curve, Matrix4, Quaternion, Vector3 } from "three";

export const MOSCOW = { lat: 55.7558, lng: 37.6173 } as const;
export const ROUTE_SEGMENTS = 128;
export const MARKER_RADIUS = 1.016;
export const MIN_ROUTE_ANGLE = 1e-6;

const NORTH = new Vector3(0, 1, 0);
const EAST = new Vector3(1, 0, 0);
const CENTER = new Vector3();
const RADIANS = Math.PI / 180;

export function point(lat: number, lng: number, radius = 1) {
  const latitude = lat * RADIANS;
  const longitude = lng * RADIANS;
  return new Vector3(
    radius * Math.cos(latitude) * Math.sin(longitude),
    radius * Math.sin(latitude),
    radius * Math.cos(latitude) * Math.cos(longitude),
  );
}

export function hasRouteLocation(location: {
  lat: number;
  lng: number;
  country: string;
  isAuto?: boolean;
}) {
  const { lat, lng, country, isAuto } = location;
  return (
    Number.isFinite(lat) &&
    Number.isFinite(lng) &&
    Math.abs(lat) <= 90 &&
    Math.abs(lng) <= 180 &&
    (lat !== 0 || lng !== 0 || (!isAuto && !!country && country !== "??"))
  );
}

export class RaisedRoute extends Curve<Vector3> {
  readonly from: Vector3;
  readonly to: Vector3;
  readonly normal: Vector3;
  readonly angle: number;
  private readonly tangent: Vector3;
  private readonly lift: number;

  constructor(from: Vector3, to: Vector3) {
    super();
    this.from = from.clone().normalize();
    this.to = to.clone().normalize();
    this.normal = this.from.clone().cross(this.to);
    this.angle = Math.atan2(this.normal.length(), this.from.dot(this.to));
    if (this.normal.lengthSq() < 1e-24) {
      // Exact antipodes admit infinitely many routes. Choose a meridian steadily.
      this.normal.crossVectors(
        this.from,
        Math.abs(this.from.y) < 0.9 ? NORTH : EAST,
      );
    }
    this.normal.normalize();
    this.tangent = this.normal.clone().cross(this.from);
    this.lift = 0.105 * Math.min(this.angle, 1);
  }

  getPoint(t: number, target = new Vector3()) {
    if (t <= 0) return target.copy(this.from).multiplyScalar(MARKER_RADIUS);
    if (t >= 1) return target.copy(this.to).multiplyScalar(MARKER_RADIUS);
    const theta = this.angle * t;
    return target
      .copy(this.from)
      .multiplyScalar(Math.cos(theta))
      .addScaledVector(this.tangent, Math.sin(theta))
      .multiplyScalar(MARKER_RADIUS + this.lift * Math.sin(Math.PI * t));
  }
}

export function fitRoute(route: RaisedRoute, aspect: number, fov: number) {
  const offset = 14 * RADIANS;
  const bowSide = route.normal.y > 0 ? -1 : 1;
  const view = route
    .getPoint(0.5)
    .normalize()
    .multiplyScalar(Math.cos(offset))
    .addScaledVector(route.normal, bowSide * Math.sin(offset));
  const rotation = new Quaternion()
    .setFromRotationMatrix(new Matrix4().lookAt(view, CENTER, NORTH))
    .invert();
  const halfHeight = Math.tan((fov * RADIANS) / 2);
  let distance = 2.45;
  const sample = new Vector3();
  for (let i = 0; i <= ROUTE_SEGMENTS; i++) {
    route.getPoint(i / ROUTE_SEGMENTS, sample).applyQuaternion(rotation);
    // Reserve room beside the route for labels and below it for the status panel.
    distance = Math.max(
      distance,
      sample.z + Math.abs(sample.x) / (aspect * halfHeight * 0.78),
      sample.z +
        Math.abs(sample.y) / (halfHeight * (sample.y < 0 ? 0.4 : 0.75)),
    );
  }
  const endpointDepth =
    MARKER_RADIUS *
    Math.min(
      route.from.clone().applyQuaternion(rotation).z,
      route.to.clone().applyQuaternion(rotation).z,
    );
  const limbDistance = (MARKER_RADIUS ** 2 + 0.02) / endpointDepth;
  if (limbDistance > 0 && limbDistance <= 4.25) {
    distance = Math.max(distance, limbDistance + 0.05);
  }
  return { rotation, distance };
}
