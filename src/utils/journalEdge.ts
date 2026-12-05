type Point = [number, number];

/** 连线避开印章，端点供纸面上的圆点使用。 */
export function journalEdge([px, py]: Point, [cx, cy]: Point, radius: number) {
  let start: Point;
  let end: Point;
  let d: string;
  if (cx > px) {
    start = [px + radius, py];
    end = [cx - radius, cy];
    const k = (end[0] - start[0]) / 2;
    d = `M ${start[0]} ${start[1]} C ${start[0] + k} ${start[1]}, ${end[0] - k} ${end[1]}, ${end[0]} ${end[1]}`;
  } else {
    const down = cy >= py ? 1 : -1;
    start = [px, py + radius * down];
    end = [cx, cy - radius * down];
    const k = (end[1] - start[1]) / 2;
    d = `M ${start[0]} ${start[1]} C ${start[0]} ${start[1] + k}, ${end[0]} ${end[1] - k}, ${end[0]} ${end[1]}`;
  }
  return { d, ends: [start, end] };
}
