/**
 * Ramène un panneau à la fin de son contenu, si celui-ci a raccourci. WebKit ne le fait pas pendant
 * que le panneau glisse, et laisse alors un vide.
 */
export function settle(view: Element): void {
  const [left, top] = [view.scrollWidth - view.clientWidth, view.scrollHeight - view.clientHeight];
  if (view.scrollLeft > left || view.scrollTop > top) {
    view.scrollTo({
      left: Math.min(view.scrollLeft, left),
      top: Math.min(view.scrollTop, top),
      behavior: 'instant',
    });
  }
}

/**
 * Amène un élément au milieu de son panneau, et ne fait défiler que ce panneau. `scrollIntoView`
 * déplace aussi tout ce qui l'entoure, jusqu'à la fenêtre : le menu du haut pouvait en sortir.
 */
export function centre(view: Element, target: Element, behavior: ScrollBehavior = 'instant'): void {
  const [box, frame] = [target.getBoundingClientRect(), view.getBoundingClientRect()];
  const clamp = (place: number, most: number): number => Math.max(0, Math.min(place, most));
  view.scrollTo({
    left: clamp(
      view.scrollLeft + box.left - frame.left - (view.clientWidth - box.width) / 2,
      view.scrollWidth - view.clientWidth,
    ),
    top: clamp(
      view.scrollTop + box.top - frame.top - (view.clientHeight - box.height) / 2,
      view.scrollHeight - view.clientHeight,
    ),
    behavior,
  });
}
