"""physiqz: a physics simulation engine.

>>> import physiqz
>>> r = physiqz.run("pendulum", angle="90 deg")
>>> r.summary["exact_period"]        # doctest: +SKIP
2.368246...
>>> r["theta"]                       # one column, as a list
"""

from __future__ import annotations

import json
import os
from collections.abc import Mapping
from typing import Any, Union

from . import _physiqz

__version__: str = _physiqz.VERSION
__all__ = [
    "Result", "check", "constants", "convert", "cores", "model", "models",
    "quantities", "run", "sweep", "template", "uncertainty", "validate",
]

#: A scenario file, scenario text (TOML or JSON), a mapping, or the name of a model.
Source = Union[str, "os.PathLike[str]", Mapping[str, Any]]


class Result:
    """Columns of numbers with their units, summary values, and the scenario they came from."""

    def __init__(self, data: dict[str, Any]):
        #: The complete result as plain Python data.
        self.data = data
        columns = data.get("columns")
        if columns is None:
            columns = [data["parameter"], *data["summary"]]
        nan = float("nan")
        #: Column name -> list of values.
        self.columns: dict[str, list[float]] = {
            c["name"]: [nan if v is None else v for v in c["values"]] for c in columns
        }
        #: Column name -> SI unit.
        self.units: dict[str, str] = {c["name"]: c["unit"] for c in columns}
        #: Name -> value; empty for a sweep, whose summary values are the columns.
        self.summary: dict[str, float] = (
            {s["name"]: s["value"] for s in data["summary"]} if "columns" in data else {}
        )

    def __getitem__(self, name: str) -> list[float]:
        return self.columns[name]

    def __repr__(self) -> str:
        rows = len(next(iter(self.columns.values())))
        return f"<physiqz.Result {self.data['model']}: {', '.join(self.columns)}; {rows} rows>"

    @property
    def scenario(self) -> dict[str, Any]:
        return self.data["scenario"]

    @property
    def warnings(self) -> list[str]:
        return self.data["warnings"]

    def to_numpy(self) -> dict[str, Any]:
        """Column name -> NumPy array."""
        import numpy

        return {name: numpy.asarray(values) for name, values in self.columns.items()}

    def to_pandas(self) -> Any:
        """A pandas DataFrame with one column per quantity."""
        import pandas

        return pandas.DataFrame(self.columns)


def _scenario(source: Source, parameters: Mapping[str, Any]) -> str:
    if isinstance(source, Mapping):
        scenario = {"format": 1, **source}
    else:
        text = os.fspath(source)
        is_text = isinstance(source, str) and ("\n" in text or text.lstrip().startswith("{"))
        if not is_text and text.endswith((".toml", ".json")):
            with open(text, encoding="utf-8") as file:
                text, is_text = file.read(), True
        scenario = json.loads(_physiqz.check(text)) if is_text else {"format": 1, "model": text}
    if parameters:
        scenario["parameters"] = {**scenario.get("parameters", {}), **parameters}
    return json.dumps(scenario)


def check(source: Source, **parameters: Any) -> dict[str, Any]:
    """Check a scenario without running it and return its normal form."""
    return json.loads(_physiqz.check(_scenario(source, parameters)))


def run(source: Source, **parameters: Any) -> Result:
    """Simulate. Parameters are quantities such as ``angle="30 deg"``."""
    return Result(json.loads(_physiqz.run(_scenario(source, parameters))))


def sweep(source: Source, over: str | None = None, start: Any = None, stop: Any = None,
          steps: int = 21, spacing: str = "linear", **parameters: Any) -> Result:
    """Vary one parameter: give ``over``, ``start`` and ``stop``, or a scenario with a sweep."""
    text = _scenario(source, parameters)
    if over is not None:
        scenario = json.loads(text)
        scenario["sweep"] = {
            "parameter": over, "from": start, "to": stop, "steps": steps, "spacing": spacing,
        }
        text = json.dumps(scenario)
    return Result(json.loads(_physiqz.sweep(text)))


def uncertainty(source: Source, samples: int | None = None, seed: int | None = None,
                **parameters: Any) -> dict[str, dict[str, Any]]:
    """Propagate parameters written like ``speed="20 +/- 0.1 m/s"`` by Monte Carlo.

    Returns quantity name -> nominal, mean, std_dev, low, high, count and unit.
    """
    scenario = json.loads(_scenario(source, parameters))
    given = {"samples": samples, "seed": seed}
    scenario["uncertainty"] = {
        **scenario.get("uncertainty", {}), **{k: v for k, v in given.items() if v is not None},
    }
    result = json.loads(_physiqz.uncertainty(json.dumps(scenario)))
    return {s.pop("name"): s for s in result["summary"]}


def models() -> list[dict[str, Any]]:
    """Describe every model."""
    return json.loads(_physiqz.models())


def model(name: str) -> dict[str, Any]:
    """Describe one model: equations, parameters, columns, assumptions, references."""
    return json.loads(_physiqz.model(name))


def template(name: str) -> str:
    """A scenario file, in TOML: every parameter of a model, or with ``"setup"`` an assembly."""
    return _physiqz.template(name)


def validate() -> list[dict[str, Any]]:
    """Check every core against exact solutions, conservation laws and the other cores."""
    return json.loads(_physiqz.validate())


def cores() -> list[dict[str, Any]]:
    """The cores, the laws each of them owns and where its results hold."""
    return json.loads(_physiqz.cores())


def quantities() -> list[dict[str, str]]:
    """The common dictionary: name, unit and sign of every quantity."""
    return json.loads(_physiqz.quantities())


def constants() -> dict[str, dict[str, Any]]:
    """Physical constants by symbol, in SI units."""
    return {c.pop("symbol"): c for c in json.loads(_physiqz.constants())}


def convert(quantity: str, unit: str) -> float:
    """``convert("90 km/h", "m/s") == 25.0``"""
    return _physiqz.convert(quantity, unit)
