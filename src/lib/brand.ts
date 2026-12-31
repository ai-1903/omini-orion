import brandJson from "../../brand.json";

interface Brand {
  readonly org: { readonly name: string };
  readonly product: {
    readonly name: string;
    readonly fullName: string;
    readonly repoUrl: string;
    readonly repoGitUrl: string;
  };
  readonly ominiChatNet: { readonly name: string; readonly chatProductName: string };
  readonly ominiNet: {
    readonly name: string;
    readonly broadcastPrefix: string;
    readonly poweredByText: string;
    readonly poweredByUrl: string;
  };
}

export const BRAND: Brand = brandJson;
