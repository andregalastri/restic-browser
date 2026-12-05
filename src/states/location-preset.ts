/** biome-ignore-all lint/complexity/useLiteralKeys: clarity */
import * as mobx from "mobx";

import { restic } from "../backend/restic";
import { Location } from "./location";

// -------------------------------------------------------------------------------------------------

/*!
 * Represents an observable repository location preset item,
 * which basically is just a location with a display name.
 */

export class LocationPreset {
  id: string = crypto.randomUUID();

  @mobx.observable
  name: string = "Nova conexão";

  @mobx.observable
  location: Location = new Location();

  constructor() {
    mobx.makeObservable(this);
  }

  // assign from JSON
  fromJSON(json: any) {
    if (typeof json["id"] === "string" && json["id"]) {
      this.id = json["id"];
    }
    const name = (json["name"] as string) || "Perfil sem nome";
    const location = new restic.Location(json["location"]);
    this.name = name;
    this.location.setFromResticLocation(location);
  }

  // convert to JSON
  toJSON(): any {
    return {
      id: this.id,
      name: this.name,
      location: new restic.Location(this.location),
    };
  }

  // reset all location properties
  @mobx.action
  reset(): void {
    this.name = "Sem nome";
    this.location.reset();
  }
}
