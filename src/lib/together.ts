/** What `read` gives, held back until `beside` is over too - but no longer than
 * `most` milliseconds past the read, and not at all for a read that failed. */
export async function together<T>(read: Promise<T>, beside: Promise<unknown>, most: number): Promise<T> {
  const over = beside.catch(() => undefined)
  const value = await read
  let timer: ReturnType<typeof setTimeout> | undefined
  const enough = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, most)
  })
  await Promise.race([over, enough])
  clearTimeout(timer)
  return value
}
