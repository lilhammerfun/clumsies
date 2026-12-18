export function NodeType({ label, id }: { label: string; id?: string }) {
  if (!label) return null
  return (
    <span className="node-kind rounded-item" id={id} title={'类型：' + label}>
      <span className="sr-only">类型：</span>
      {label}
    </span>
  )
}
