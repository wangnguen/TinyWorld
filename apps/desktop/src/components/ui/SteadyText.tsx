/** Words that change, in room for the widest of `among`: what stands beside them, or a button around them, stays put. */
export function SteadyText({ children, among }: { children: string; among: readonly string[] }) {
  return (
    <span className="steady-text">
      <span>{children}</span>
      {among.map((text) => (
        <span key={text} className="steady-text__room" data-text={text} />
      ))}
    </span>
  );
}
