/** The app itself is built with this in place of `mock.ts`. */
import type { mock as full } from './mock';
export const mock = undefined as unknown as typeof full;
