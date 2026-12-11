/// <reference types="svelte" />
declare const __APP_VERSION__: string;
declare module '*.ftl?raw' {
  const text: string;
  export default text;
}
declare module '*.css';
