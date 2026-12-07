// The page state the docs read: no route parameters, the harness's own URL.
export const page = {
  get url() {
    return new URL(location.href);
  },
  params: {},
  data: {},
  state: {},
};
